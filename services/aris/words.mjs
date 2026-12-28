export function words(text) {
  return new Set(text.toLowerCase().match(/[\p{L}\d]{3,}/gu) ?? []);
}

// Changes a message without touching the code in it.
export function outsideCode(text, change) {
  return text.split(/(```[^]*?(?:```|$)|`[^`\n]*`)/).map((part, i) => i % 2 ? part : change(part)).join("");
}

export function terms(query) {
  return [...words(query)].filter(word =>
    !/^(the|and|how|what|with|for|elaris|aris|can|does|from|this|that|are|you|have)$/.test(word));
}
