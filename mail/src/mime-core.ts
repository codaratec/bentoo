// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
import { invokeRuntime, runtimeInfo } from './runtime.ts';
export interface Journal {
    now?: number;
    invalidNow?: number;
    random: Uint8Array[];
}
const stats = { rustCalls: 0, compatibilityCalls: 0, hostPrimitives: 0, lastBackend: 'rust-wasm', reason: '' };
export const mimeRuntimeStats = () => Object.freeze({ ...stats });
export function mimeCompatibility<T>(reason: string, fallback: () => T): T { stats.compatibilityCalls++; stats.lastBackend = 'javascript'; stats.reason = reason; return fallback(); }
class Compatibility extends Error {
}
export function wireText(value: string): unknown {
    if (typeof value !== 'string')
        return value;
    if (value.length > 4000000)
        return value;
    for (let i = 0; i < value.length; i++) {
        const c = value.charCodeAt(i);
        if (c >= 0xD800 && c <= 0xDBFF) {
            const n = value.charCodeAt(++i);
            if (n >= 0xDC00 && n <= 0xDFFF)
                continue;
        }
        else if (!(c >= 0xDC00 && c <= 0xDFFF))
            continue;
        return { utf16: Array.from({ length: value.length }, (_, j) => value.charCodeAt(j)) };
    }
    return value;
}
export function unwireText(value: unknown): string { if (typeof value === 'string')
    return value; const units = (value as {
    utf16: number[];
}).utf16; let out = ''; for (let i = 0; i < units.length; i += 4096)
    out += String.fromCharCode(...units.slice(i, i + 4096)); return out; }
function decodeValue(value: unknown): unknown { if (!value || typeof value !== 'object')
    return value; if (Object.keys(value).length === 1 && Array.isArray((value as {
    utf16?: unknown;
}).utf16))
    return unwireText(value); if (Array.isArray(value))
    return value.map(decodeValue); for (const key of Object.keys(value))
    (value as Record<string, unknown>)[key] = decodeValue((value as Record<string, unknown>)[key]); return value; }
const aliases = new Map([['cp932', 'shift_jis'], ['ms932', 'shift_jis'], ['windows-932', 'shift_jis'], ['cp936', 'gbk'], ['ms936', 'gbk'], ['cp949', 'euc-kr'], ['ms949', 'euc-kr'], ['cp950', 'big5'], ['cp1250', 'windows-1250'], ['cp1251', 'windows-1251'], ['cp1253', 'windows-1253'], ['cp1254', 'windows-1254'], ['cp1255', 'windows-1255'], ['cp1256', 'windows-1256'], ['cp1257', 'windows-1257'], ['cp1258', 'windows-1258'], ['iso-8859-1-windows-3.1-latin-1', 'windows-1252'], ['utf-8-sig', 'utf-8'], ['utf_8', 'utf-8']]);
const utf8 = new TextDecoder('utf-8', { fatal: true }), latin = new TextDecoder('windows-1252'), decoders = new Map<string, TextDecoder | null>();
function decode(bytes: string, charset: string): string {
    const b = new Uint8Array(bytes.length);
    for (let i = 0; i < b.length; i++)
        b[i] = bytes.charCodeAt(i);
    const label = charset.trim().toLowerCase();
    if (!label || label === 'us-ascii' || label === 'ascii' || label === 'ansi_x3.4-1968') {
        try {
            return utf8.decode(b);
        }
        catch {
            return latin.decode(b);
        }
    }
    const key = aliases.get(label) ?? label;
    let decoder = decoders.get(key);
    if (decoder === undefined) {
        try {
            decoder = new TextDecoder(key);
        }
        catch {
            decoder = null;
        }
        if (decoders.size < 64)
            decoders.set(key, decoder);
    }
    return (decoder ?? latin).decode(b);
}
function primitive(kind: string, args: Record<string, unknown>, journal: Journal): unknown {
    stats.hostPrimitives++;
    if (kind === 'lower' || kind === 'upper') {
        const text = unwireText(args.text);
        return wireText(kind === 'lower' ? text.toLowerCase() : text.toUpperCase());
    }
    if (kind === 'decode')
        return wireText(decode(unwireText(args.bytes), unwireText(args.charset)));
    if (kind === 'dateParse') {
        const n = Date.parse(unwireText(args.text));
        return Number.isFinite(n) ? n : null;
    }
    if (kind === 'now') {
        journal.now = Date.now();
        return Number.isFinite(journal.now) ? journal.now : { number: String(journal.now) };
    }
    if (kind === 'random') {
        const bytes = crypto.getRandomValues(new Uint8Array(args.length as number));
        journal.random.push(bytes);
        let out = '';
        for (const c of bytes)
            out += String.fromCharCode(c);
        return out;
    }
    if (kind === 'dateParts') {
        const ms = args.ms && typeof args.ms === 'object' ? Number((args.ms as {
            number: string;
        }).number) : args.ms as number;
        let d = new Date(ms);
        if (!Number.isFinite(d.getTime())) {
            journal.invalidNow = new Date().getTime();
            d = new Date(journal.invalidNow);
        }
        return [d.getUTCDay(), d.getUTCDate(), d.getUTCMonth(), d.getUTCFullYear(), d.getUTCHours(), d.getUTCMinutes(), d.getUTCSeconds()];
    }
    throw new Compatibility('unknown MIME host primitive');
}
export function mimeCall(op: string, data: Record<string, unknown>, fallback: (journal: Journal) => unknown, convert: (out: unknown) => unknown = out => out): unknown {
    const journal: Journal = { random: [] };
    try {
        if (runtimeInfo().backend !== 'rust-wasm')
            throw new Compatibility('MIME runtime unavailable');
        const pending: unknown[] = [data];
        let units = 0, slots = 0;
        while (pending.length) {
            const value = pending.pop();
            if (typeof value === 'string') {
                units += value.length;
                if (units > 4000000)
                    throw new Compatibility('MIME text projection budget');
            }
            else if (value && typeof value === 'object') {
                if (Object.keys(value).length === 1 && Array.isArray((value as {
                    utf16?: unknown;
                }).utf16)) {
                    units += (value as {
                        utf16: number[];
                    }).utf16.length;
                    if (units > 4000000)
                        throw new Compatibility('MIME UTF16 projection budget');
                    continue;
                }
                const values = Object.values(value);
                slots += values.length;
                if (slots > 4000000)
                    throw new Compatibility('MIME slots projection budget');
                pending.push(...values.slice(0, 20000));
                if (values.length > 20000)
                    throw new Compatibility('MIME vector projection budget');
            }
        }
        const host: Record<string, unknown> = Object.create(null);
        const input = JSON.stringify(data);
        if (input.length > 8000000)
            throw new Compatibility('MIME input projection budget');
        let traffic = 0;
        for (let round = 0; round < 128; round++) {
            traffic += input.length + JSON.stringify(host).length;
            if (traffic > 64000000)
                throw new Compatibility('MIME continuation byte budget');
            const reply = invokeRuntime({ op: `mail.mime.${op}`, ...data, host });
            if (!reply?.ok)
                throw new Compatibility('MIME input, work or result budget');
            const requests = reply.requests as Array<{
                id: string;
                kind: string;
                args: Record<string, unknown>;
            }> | undefined;
            if (!requests?.length) {
                stats.rustCalls++;
                stats.lastBackend = 'rust-wasm';
                stats.reason = '';
                return convert(decodeValue(reply.result));
            }
            let added = false;
            for (const request of requests) {
                if (Object.hasOwn(host, request.id))
                    continue;
                host[request.id] = primitive(request.kind, request.args, journal);
                added = true;
            }
            if (!added)
                throw new Compatibility('MIME primitive continuation did not advance');
        }
        throw new Compatibility('MIME primitive continuation budget');
    }
    catch (error) {
        if (!(error instanceof Compatibility))
            throw error;
        stats.compatibilityCalls++;
        stats.lastBackend = 'javascript';
        stats.reason = error.message;
        return fallback(journal);
    }
}
