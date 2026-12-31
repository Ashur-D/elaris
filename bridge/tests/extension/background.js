const url = "https://elaris.test/";
const whatISee = async () => {
    const { runs = 0 } = await browser.storage.local.get("runs");
    await browser.storage.local.set({ runs: runs + 1 });
    const cookies = await browser.cookies.getAll({ url });
    await browser.cookies.set({ url, name: "seen", value: "yes", expirationDate: Date.now() / 1000 + 3600 });
    const tabs = await browser.tabs.query({});
    return {
        runs: runs + 1,
        cookies: cookies.length,
        origin: browser.runtime.getURL(""),
        tabs: tabs.map(tab => tab.url).join(" "),
    };
};
browser.runtime.onMessage.addListener((message, sender) => {
    if (message === "what-do-you-see") return whatISee();
    if (message === "choose-login") {
        if (!sender.tab || !(sender.frameId > 0))
            return Promise.reject(new Error("Expected a picker frame in a tab"));
        return browser.tabs.sendMessage(sender.tab.id, {
            username: "example",
            password: "fixture"
        }, { frameId: 0 });
    }
});
