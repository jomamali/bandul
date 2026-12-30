// Rewrites {{choose:A|B}} into inline <select> markup before markdown parsing.
// Code fences and inline code spans are left untouched.
export function rewriteChoose(source: string, filename: string): string {
  let fenced = false;
  return source
    .split("\n")
    .map((line) => {
      if (/^\s*(```+|~~~+)/.test(line)) {
        fenced = !fenced;
        return line;
      }
      if (fenced) return line;
      return line
        .split(/(`+[^`]*`+)/g)
        .map((part, i) => (i % 2 === 0 ? replaceTokens(part, filename) : part))
        .join("");
    })
    .join("\n");
}

// Emits {{start: ...}} as a display Typst placeholder at its original position
// and strips {{expect: ...}} so the target stays hidden.
export function rewriteTypst(source: string): string {
  const escaped = (s: string) =>
    s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  return source
    .replace(/\{\{start:([^{}\n]*)\}\}/g, (_match, body: string) => {
      return `<span class="alj-typst" data-typst="${escaped(body.trim())}" data-kind="start"></span>`;
    })
    .replace(/^[ \t]*\{\{expect:[^{}\n]*\}\}[ \t]*$/gm, "")
    .replace(/\{\{expect:[^{}\n]*\}\}/g, "");
}

function replaceTokens(text: string, filename: string): string {
  return text.replace(/\{\{choose:([^{}\n]*)\}\}/g, (match, body: string) => {
    const options = body.split("|").map((s) => s.trim());
    if (options.length < 2 || options.some((s) => !s)) {
      throw new Error(`${filename}: malformed choice ${match} (expected {{choose:A|B}})`);
    }
    const used = new Set<string>();
    const items = options.map((label) => {
      let value = label.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "option";
      if (used.has(value)) value += `-${used.size}`;
      used.add(value);
      return { label, value };
    });
    const escaped = (s: string) =>
      s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    const opts = items
      .map((o) => `<option value="${escaped(o.value)}">${escaped(o.label)}</option>`)
      .join("");
    const label = `Choose: ${items.map((o) => o.label).join(" or ")}`;
    return `<select class="inline-choice" data-choice aria-label="${escaped(label)}">${opts}</select>`;
  });
}
