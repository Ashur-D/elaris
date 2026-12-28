// SPDX-License-Identifier: GPL-3.0-only

pub fn lowercase_into<'a>(text: &str, buffer: &'a mut String) -> &'a str {
    if text.is_ascii() {
        text.clone_into(buffer);
        buffer.make_ascii_lowercase();
    } else {
        *buffer = text.to_lowercase();
    }
    buffer
}
