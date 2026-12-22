browser.runtime.onMessage.addListener((message, sender) => {
    if (message === "choose-login" && sender.tab && sender.frameId > 0) {
        return browser.tabs.sendMessage(sender.tab.id, {
            username: "example",
            password: "fixture"
        }, { frameId: 0 });
    }
});
