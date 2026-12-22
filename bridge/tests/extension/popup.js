document.querySelector("button").addEventListener("click", async () => {
    await navigator.clipboard.writeText("fixture-\u03c0");
    if (window !== window.top) {
        await browser.runtime.sendMessage("choose-login");
        return;
    }
    document.body.style.height = "240px";
    document.title = "Expanded";
});
