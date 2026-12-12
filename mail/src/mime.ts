// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Live import/reader/composer surface. Algorithms live in this app's WASM;
// the frozen implementation recovers one entire operation.
import * as reference from './mime-reference.ts';
import { mimeCall, wireText, mimeCompatibility } from './mime-core.ts';
import type { Address, ParsedMessage, Summary, Outgoing } from './mime-reference.ts';
export type { Address, Part, ParsedMessage, Summary, Outgoing } from './mime-reference.ts';
export { mimeRuntimeStats } from './mime-core.ts';
function standardBytes(value:unknown):value is Uint8Array {
    return value instanceof Uint8Array && Object.getPrototypeOf(value)===Uint8Array.prototype && !['byteLength','length','subarray','buffer','byteOffset'].some(key=>Object.hasOwn(value,key)) && Object.getOwnPropertySymbols(value).length===0;
}
export function bytesToBinary(bytes: Uint8Array): string {
    if (!standardBytes(bytes))
        return mimeCompatibility('MIME nonstandard byte vector', () => reference.bytesToBinary(bytes));
    if (bytes.byteLength > 4000000)
        return mimeCompatibility('MIME bytes projection budget', () => reference.bytesToBinary(bytes));
    const raw = reference.bytesToBinary(bytes);
    return mimeCall('bytesToBinary', { text: wireText(raw) }, () => raw) as string;
}
export function binaryToBytes(raw: string): Uint8Array {
    if (typeof raw !== 'string')
        return reference.binaryToBytes(raw);
    const result = mimeCall('binaryToBytes', { text: wireText(raw) }, () => reference.bytesToBinary(reference.binaryToBytes(raw))) as string;
    return reference.binaryToBytes(result);
}
export function decodeWords(raw: string): string { if (typeof raw !== 'string')
    return reference.decodeWords(raw); return mimeCall('decodeWords', { text: wireText(raw) }, () => reference.decodeWords(raw)) as string; }
export function parseAddressList(raw: string): Address[] { if (typeof raw !== 'string')
    return reference.parseAddressList(raw); return mimeCall('addresses', { text: wireText(raw) }, () => reference.parseAddressList(raw)) as Address[]; }
function parts(message: ParsedMessage): ParsedMessage { for (const part of [...message.attachments, ...message.inline])
    part.bytes = reference.binaryToBytes(part.bytes as unknown as string); return message; }
export function parseMessage(raw: string): ParsedMessage {
    const value = typeof raw === 'string' ? raw : '';
    try {
        return mimeCall('parse', { text: wireText(value) }, () => reference.parseMessage(value), out => parts(out as ParsedMessage)) as ParsedMessage;
    }
    catch {
        return mimeCompatibility('MIME parser host primitive failed', () => reference.parseMessage(''));
    }
}
export function summarize(raw: string): Summary { const value = typeof raw === 'string' ? raw : ''; try {
    return mimeCall('summarize', { text: wireText(value) }, () => reference.summarize(value)) as Summary;
}
catch {
    return mimeCompatibility('MIME summary host primitive failed', () => reference.summarize(''));
} }
export function looksLikeMbox(raw: string): boolean { if (typeof raw !== 'string')
    return reference.looksLikeMbox(raw); return mimeCall('looksMbox', { text: wireText(raw) }, () => reference.looksLikeMbox(raw)) as boolean; }
export function splitMbox(raw: string): string[] { if (typeof raw !== 'string')
    return reference.splitMbox(raw); return mimeCall('splitMbox', { text: wireText(raw) }, () => reference.splitMbox(raw)) as string[]; }
class Projection extends Error {
}
function plain(v: unknown): boolean { return !!v && typeof v === 'object' && [Object.prototype, null].includes(Object.getPrototypeOf(v)) && Reflect.ownKeys(v).every(key => { const d = Object.getOwnPropertyDescriptor(v, key)!; return typeof key==='string' && !d.get && !d.set && d.enumerable; }); }
function dense(value: unknown): value is unknown[] {
    return Array.isArray(value) && value.length<=20000 && Object.getPrototypeOf(value)===Array.prototype && Reflect.ownKeys(value).length===value.length+1 && Reflect.ownKeys(value).every(key=>key==='length'||typeof key==='string'&&/^(0|[1-9]\d*)$/.test(key)&&Number(key)<value.length&&'value' in Object.getOwnPropertyDescriptor(value,key)!);
}
function outgoingShape(message:Outgoing):void {
    if(!plain(message)||!Object.hasOwn(message,'from')||!plain(message.from))throw new Projection();
    const strings=(value:object,keys:string[])=>{const record=value as Record<string,unknown>;for(const key of keys){if(key in record&&!Object.hasOwn(record,key))throw new Projection();const v=record[key];if(v!==null&&v!==undefined&&typeof v!=='string')throw new Projection();}};
    if(['to','cc','attachments','calendar','references','date'].some(key=>key in message&&!Object.hasOwn(message,key)))throw new Projection();
    strings(message,['subject','text','messageId','inReplyTo']);strings(message.from,['addr','name']);
    if(message.date!==null&&message.date!==undefined&&typeof message.date!=='number')throw new Projection();
    for(const key of ['to','cc'] as const){const list=message[key];if(list===null||list===undefined)continue;if(!dense(list)||!list.every(plain))throw new Projection();for(const address of list)strings(address,['addr','name']);}
    if(message.references!==null&&message.references!==undefined&&(!dense(message.references)||message.references.some(v=>typeof v!=='string')))throw new Projection();
    if(message.calendar!==null&&message.calendar!==undefined){if(!plain(message.calendar))throw new Projection();strings(message.calendar,['method','text']);}
    if(message.attachments!==null&&message.attachments!==undefined){if(!dense(message.attachments)||!message.attachments.every(plain))throw new Projection();for(const a of message.attachments){strings(a,['filename','type']);if('bytes' in a&&!Object.hasOwn(a,'bytes')||a.bytes!==null&&a.bytes!==undefined&&!standardBytes(a.bytes))throw new Projection();}}
}
function project(value: unknown, depth = 0, budget = { units: 0, slots: 0 }): unknown {
    if (depth > 8)
        throw new Projection();
    if (typeof value === 'string') {
        budget.units += value.length;
        if (budget.units > 4000000)
            throw new Projection();
        return wireText(value);
    }
    if (typeof value === 'number')
        return Number.isFinite(value) ? value : { number: String(value) };
    if (value === undefined || value === null)
        return null;
    if (value instanceof Uint8Array && Object.getPrototypeOf(value) === Uint8Array.prototype) {
        if (!standardBytes(value)) throw new Projection();
        budget.units += value.byteLength;
        if (budget.units > 4000000)
            throw new Projection();
        return wireText(reference.bytesToBinary(value));
    }
    if (Array.isArray(value) && Object.getPrototypeOf(value) === Array.prototype) {
        budget.slots += value.length;
        if (budget.slots > 20000)
            throw new Projection();
        if (!dense(value))
            throw new Projection();
        return value.map(v => project(v, depth + 1, budget));
    }
    if (!plain(value))
        throw new Projection();
    const result: Record<string, unknown> = Object.create(null);
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
        if (++budget.slots > 20000)
            throw new Projection();
        result[k] = project(v, depth + 1, budget);
    }
    return result;
}
export function buildMessage(message: Outgoing): string {
    let input: unknown;
    try {
        outgoingShape(message);
        input = project(message);
    }
    catch {
        return mimeCompatibility('MIME outgoing projection requires compatibility', () => reference.buildMessage(message));
    }
    return mimeCall('build', { message: input }, journal => reference.buildMessage(message, {
        now: () => journal.now ?? Date.now(),
        invalidNow: () => journal.invalidNow ?? new Date().getTime(),
        random: n => { const old = journal.random.shift(); if (old) {
            if (old.length !== n)
                throw new Error('MIME recovery entropy schedule mismatch');
            return old;
        } return crypto.getRandomValues(new Uint8Array(n)); },
    })) as string;
}
