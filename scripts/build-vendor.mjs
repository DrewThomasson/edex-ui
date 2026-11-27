import { build } from "esbuild";
import { cpSync, mkdirSync } from "node:fs";

mkdirSync("ui/vendor/pdfjs", { recursive: true });
await build({
    entryPoints: ["web-src/vendor.js"],
    bundle: true,
    minify: true,
    format: "iife",
    target: ["safari15", "chrome100"],
    outfile: "ui/vendor/vendor.js",
    logLevel: "info"
});
cpSync("node_modules/@xterm/xterm/css/xterm.css", "ui/vendor/xterm.css");
cpSync("node_modules/augmented-ui/augmented.css", "ui/vendor/augmented.css");
cpSync("node_modules/pdfjs-dist/build/pdf.min.js", "ui/vendor/pdfjs/pdf.js");
cpSync("node_modules/pdfjs-dist/build/pdf.worker.min.js", "ui/vendor/pdfjs/pdf.worker.js");
