// Compatibility layer: gives the original eDEX-UI renderer code the few
// Node/Electron globals it expects (require, path, os, process, module,
// window.si), backed by the Tauri/Rust backend instead of Node.
"use strict";

window.global = window;
window.module = { exports: {} };
window.__dirname = ".";

const T = window.__tauri;
const _modules = window.__modules;

// --- path (POSIX subset) ---
window.path = (() => {
    const normalize = p => {
        const abs = p.startsWith("/");
        const out = [];
        p.split("/").forEach(seg => {
            if (seg === "" || seg === ".") return;
            if (seg === "..") {
                if (out.length && out[out.length - 1] !== "..") out.pop();
                else if (!abs) out.push("..");
            } else {
                out.push(seg);
            }
        });
        const s = out.join("/");
        return abs ? "/" + s : (s || ".");
    };
    const join = (...parts) => normalize(parts.filter(p => p !== "").join("/"));
    const resolve = (...parts) => {
        let r = "";
        for (let i = parts.length - 1; i >= 0; i--) {
            r = parts[i] + (r ? "/" + r : "");
            if (parts[i].startsWith("/")) break;
        }
        if (!r.startsWith("/")) r = (window.settings && window.settings.cwd ? window.settings.cwd : "/") + "/" + r;
        return normalize(r);
    };
    const basename = p => p.replace(/\/+$/, "").split("/").pop();
    const dirname = p => normalize(p.replace(/\/+$/, "").split("/").slice(0, -1).join("/") || "/");
    const extname = p => {
        const b = basename(p);
        const i = b.lastIndexOf(".");
        return i > 0 ? b.slice(i) : "";
    };
    return { join, resolve, normalize, basename, dirname, extname, sep: "/" };
})();
_modules["path"] = window.path;

// --- process / os (filled in once boot info arrives) ---
window.process = { platform: "linux", versions: {}, env: {} };
const _os = {
    platform: () => window.process.platform,
    type: () => window.__bootInfo.osType,
    uptime: () => window.__bootInfo.uptime + (performance.now() - window.__bootT0) / 1000
};
_modules["os"] = _os;

window.require = name => {
    if (name in _modules) return _modules[name];
    throw new Error(`require("${name}") is not available in the Tauri build`);
};

// --- Electron compatibility for inline onclick handlers ---
window.electron = {
    shell: {
        openPath: p => T.openPath(p),
        openExternal: u => T.openUrl(u)
    }
};
window.electronWin = {
    minimize: () => T.getCurrentWindow().minimize()
};

window.ipcLog = (type, message) => T.invoke("log", { level: type, message: String(message) }).catch(() => {});

// Mirror uncaught errors to the backend log (the original logged via signale)
window.addEventListener("error", e => window.ipcLog("error", `${e.message} at ${e.filename}:${e.lineno}:${e.colno}`));
window.addEventListener("unhandledrejection", e => window.ipcLog("error", `Unhandled rejection: ${e.reason && e.reason.stack ? e.reason.stack : e.reason}`));

// --- systeminformation proxy, same API shape as the original ---
window.si = new Proxy({}, {
    get: (target, prop) => (...args) => {
        const cb = typeof args[args.length - 1] === "function" ? args.pop() : null;
        return T.invoke("si", { call: prop, args }).then(res => {
            if (cb) cb(res);
            return res;
        });
    }
});

// --- Boot: load config + assets the original read synchronously ---
window.__bootT0 = performance.now();
window.__boot = (async () => {
    const [info, icons] = await Promise.all([
        T.invoke("boot_info"),
        fetch("assets/icons/file-icons.json").then(r => r.json())
    ]);
    window.__bootInfo = info;
    window.process.platform = info.platform;
    window.process.versions = { tauri: info.tauriVersion };
    _modules["./assets/icons/file-icons.json"] = icons;
    _modules["./assets/misc/file-icons-match.js"] = window.matchIcon;
    return info;
})();

