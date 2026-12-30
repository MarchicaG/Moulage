/** "A", "A and B", "A, B and C", with the `and` of the language; `''` for none. As `list` of `mou-io`. */
export function listOf(items: readonly string[], and: string): string {
  if (items.length <= 1) return items.join('');
  return `${items.slice(0, -1).join(', ')} ${and} ${items[items.length - 1]}`;
}
