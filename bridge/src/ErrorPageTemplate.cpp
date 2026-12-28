// SPDX-License-Identifier: GPL-3.0-only

#include <AK/String.h>

namespace Web {
extern String const& error_page_template;
String const& error_page_template = *new String(R"HTML(<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>%heading% %failed_host%</title>
<style>
:root { color-scheme: light dark; font: 16px/1.45 system-ui, sans-serif;
    --page: #f7f7f9; --card: white; --line: #dedee1; --text: #222; --muted: #616166; }
@media (prefers-color-scheme: dark) {
    :root { --page: #18191b; --card: #242425; --line: #38383a; --text: #eee; --muted: #b6b6ba; }
}
body { margin: 0; padding: 24px; background: var(--page); color: var(--text); }
main { margin: 12vh auto 0; max-width: 490px; overflow-wrap: anywhere; }
section, button { background: var(--card); border: 1px solid var(--line); }
section { border-radius: 30px; padding: 22px; }
svg { display: block; padding: 8px; border-radius: 12px; background: linear-gradient(#efa20a,#ef6500); }
h1 { font-size: 18px; line-height: 1.3; margin: 18px 0 8px; }
p { margin: 0; color: var(--muted); }
.network-error .certificate, .certificate-error .network { display: none; }
details { margin-top: 14px; font-size: 13px; color: var(--muted); }
summary, button { cursor: pointer; }
button { margin: 20px 10px; padding: 9px 22px; border-radius: 30px; color: inherit; font: inherit; font-weight: 600; }
button:hover { border-color: var(--muted); }
</style>
<body class="%page_class%">
<main>
<section>
<svg width="26" height="26" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="white" stroke-width="2" stroke-linecap="round">
<path d="M12 2 2 20h20L12 2ZM12 9v4m0 3v.2"/>
</svg>
<h1>%heading% %failed_host%</h1>
<p class="network">%error_message%</p>
<p class="certificate">Elaris couldn’t verify this site’s identity. Someone could be trying to read your passwords or messages.</p>
<details><summary>Show Details</summary>
<div>%failed_url%</div>
<div %certificate_details_hidden%>%certificate_details%</div>
<p %certificate_setting_hidden%>%certificate_setting_hint%</p>
</details>
</section>
<button type="button" id="%action_id%" data-url="%failed_url%" onclick="%action_handler%" autofocus><span class="network">Try Again</span><span class="certificate">Go Back</span></button>
</main></body></html>)HTML"_string);
} // namespace Web
