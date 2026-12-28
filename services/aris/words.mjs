export function words(text) {
  return new Set(text.toLowerCase().match(/[\p{L}\d]{3,}/gu) ?? []);
}

export function terms(query) {
  return [...words(query)].filter(word =>
    !/^(the|and|how|what|with|for|elaris|aris|can|does|from|this|that|are|you|have)$/.test(word));
}
