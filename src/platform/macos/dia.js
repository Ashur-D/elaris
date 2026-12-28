// SPDX-License-Identifier: GPL-3.0-only

function readTabs(dia) {
    if (!dia.running()) dia.launch();
    let windows = dia.windows();
    for (let attempt = 0; !windows.length && attempt < 20; attempt++) {
        delay(0.25);
        windows = dia.windows();
    }
    const seen = new Set();
    const result = [];
    for (let index = 0; index < windows.length; index++) {
        const window = windows[index];
        const profiles = window.profiles();
        for (const profile of profiles.length ? profiles : [window]) {
            const name = profiles.length ? profile.name() : "";
            for (const tab of profile.tabs()) {
                const props = tab.properties();
                if (!props.url || (props.id && seen.has(props.id))) continue;
                if (props.id) seen.add(props.id);
                result.push({
                    url: props.url,
                    title: props.title || props.name || "",
                    profile: name,
                    window: String(index),
                    pinned: Boolean(props.ispinned || props.isPinned)
                });
            }
        }
    }
    return JSON.stringify(result);
}
