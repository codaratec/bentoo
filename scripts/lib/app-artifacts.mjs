// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The basename changes for downloads; the suffix and historical release name
// remain contracts with installed hosts, old updaters and the release registry.
export const legacyShellName = (app) => `Bento_${app[0].toUpperCase() + app.slice(1)}.bento.html`
export const brandedShellName = (app) => `bentoo_${app}.bento.html`
