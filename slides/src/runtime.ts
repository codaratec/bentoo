// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// This app imports only its own independently built WASM payload.
import { createRuntime } from '../../kernel/src/runtime.ts'
import { createSlideView } from './runtime-view.ts'
import * as payload from './runtime-bytes.generated.ts'

export const { DocumentRuntime, runtimeInfo, invokeRuntime } = createRuntime(payload)
export type DocumentRuntime<T extends object> = InstanceType<typeof DocumentRuntime<T>>
export const { reconcileRuntimeView, navigateRuntime } = createSlideView(invokeRuntime)
export type { RuntimeViewSnapshot, RuntimeView } from './runtime-view.ts'
