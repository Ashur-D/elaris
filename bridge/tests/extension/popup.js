document.querySelector("button").addEventListener("click", async () => {
    const copy = navigator.clipboard.writeText("fixture-\u03c0");
    if (location.hash === "#picker") {
        try {
            await copy;
            parent.postMessage("sending login", "*");
            await browser.runtime.sendMessage("choose-login");
        } catch (error) {
            parent.postMessage(String(error), "*");
        }
        return;
    }
    await copy;
    document.body.style.height = "240px";
    document.title = "Expanded";
    try {
        const current = await browser.windows.getCurrent({ populate: true });
        if (current.tabs.length !== 1 || !current.tabs[0].active)
            throw new Error("wrong current window");
        const pinned = await browser.tabs.update(current.tabs[0].id, { pinned: true });
        if (!pinned.pinned)
            throw new Error("wrong pinned state");
        const created = await browser.windows.create({
            url: browser.runtime.getURL("sidebar.html"),
            type: "popup",
            width: 420,
            height: 520,
        });
        if (created.type !== "popup" || created.tabs.length !== 1)
            throw new Error("wrong popup window");
        const updated = await browser.windows.update(created.id, { width: 480 });
        if (updated.width !== 480)
            throw new Error("wrong popup width");
        await browser.windows.remove(created.id);
        document.title = "Window requests completed";
    } catch (error) {
        document.title = String(error);
    }
});
