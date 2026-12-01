// Asset modules handled by the native frontend build, shared by all editors.
declare module '*.css' {}
declare module '*?raw' { const text: string; export default text }
declare module '*?url' { const url: string; export default url }
declare module '*.svg' { const url: string; export default url }
