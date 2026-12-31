const picker = document.createElement("iframe");
picker.style = "position: fixed; inset: 0; border: 0";
picker.src = browser.runtime.getURL("popup.html") + "#picker";
picker.onload = () => document.title = "Picker ready";
window.addEventListener("message", event => {
    if (picker.contentWindow && event.source === picker.contentWindow)
        document.title = "Picker " + event.data;
});
browser.runtime.onMessage.addListener(login => {
    document.title = "Login received";
    picker.remove();
    for (const input of document.querySelectorAll("input")) {
        input.focus();
        input.value = login[input.name];
        input.dispatchEvent(new Event("input", { bubbles: true }));
        input.dispatchEvent(new Event("change", { bubbles: true }));
        input.blur();
    }
});
document.body.appendChild(picker);
