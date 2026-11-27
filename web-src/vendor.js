// Bundles the npm libraries the original eDEX renderer pulled in with require(),
// and registers them for the small require() shim in ui/shim.js.
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { TimeSeries, SmoothieChart } from "smoothie";
import { Howl, Howler } from "howler";
import color from "color";
import prettyBytes from "pretty-bytes";
import { nanoid } from "nanoid/non-secure";
import { invoke, Channel, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, availableMonitors } from "@tauri-apps/api/window";
import { LogicalSize } from "@tauri-apps/api/dpi";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import mimeDb from "mime-db";

// Minimal replacement for the "mime-types" package (lookup + charset only)
const extToMime = {};
for (const [type, entry] of Object.entries(mimeDb)) {
    (entry.extensions || []).forEach(ext => {
        if (!extToMime[ext] || entry.source === "iana") extToMime[ext] = type;
    });
}
const mime = {
    lookup: ext => extToMime[String(ext).toLowerCase().replace(/^.*\./, "")] || false,
    charset: type => {
        if (!type) return false;
        const entry = mimeDb[type.split(";")[0].trim().toLowerCase()];
        if (entry && entry.charset) return entry.charset;
        return /^text\//i.test(type) ? "UTF-8" : false;
    }
};

window.__modules = {
    "xterm": { Terminal },
    "xterm-addon-fit": { FitAddon },
    "xterm-addon-webgl": { WebglAddon },
    "smoothie": { TimeSeries, SmoothieChart },
    "howler": { Howl, Howler },
    "color": color,
    "pretty-bytes": prettyBytes,
    "nanoid": { nanoid },
    "nanoid/non-secure": { nanoid },
    "mime-types": mime
};
window.__tauri = {
    invoke, Channel, convertFileSrc, listen,
    getCurrentWindow, availableMonitors, LogicalSize,
    readText, writeText, openPath, openUrl
};
