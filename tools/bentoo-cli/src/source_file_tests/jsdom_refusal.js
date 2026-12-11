// SPDX-License-Identifier: MIT
// The reviewed stand-in for the optional jsdom package. The import REJECTS, so
// a rig's own try/catch takes the same no-jsdom branch it takes under Node
// without the package installed. Nothing here emulates a DOM.
throw new Error('jsdom is not installed in this runtime');
