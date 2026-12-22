// A small Markdown renderer for chat answers: headings, paragraphs, lists, quotes, code blocks,
// tables, inline code, bold, italic and links. It builds React elements (no raw HTML), so a
// model's answer can never inject markup.
import { Fragment, useState, type ReactNode } from "react";
import { openUrl } from "../lib/open";
import { tt } from "../lib/i18n";
import { asPath, findPath, type FilePath } from "../lib/filePaths";
import { PathPill } from "./PathPill";

/** How the locations of files are drawn: as they are, as pills (the chat) or as code (exports). */
export type PathStyle = "plain" | "pill" | "code";

function CopyCode({ text }: { text: string }) {
  const [ok, setOk] = useState(false);
  return (
    <button
      className="md-copy"
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(text);
          setOk(true);
          setTimeout(() => setOk(false), 1200);
        } catch {
          /* ignore */
        }
      }}
    >
      {ok ? tt("Copiado") : tt("Copiar")}
    </button>
  );
}

function inline(text: string, key = "i", paths: PathStyle = "plain"): ReactNode[] {
  const out: ReactNode[] = [];
  // Order matters: code first (its content is literal), then links, bold, italic.
  const re = /(`[^`]+`)|(\[[^\]]+\]\((https?:\/\/[^\s)]+)\))|(\*\*[^*]+\*\*)|(\*[^*\s][^*]*\*)|(_[^_\s][^_]*_)|(https?:\/\/[^\s<)]+[^\s<).,;:!?])/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let n = 0;
  const file = (f: FilePath, k: string) => (paths === "code" ? <code key={k}>{f.path + f.line}</code> : <PathPill key={k} file={f} />);
  // Bold or italic text: often it's just the file.
  const styled = (s: string, k: string) => {
    const f = paths === "plain" ? null : asPath(s);
    return f ? file(f, k) : inline(s, k, paths);
  };
  // Plain text between tokens: links to local files and the locations written as they are.
  const plain = (s: string) => {
    if (paths === "plain") {
      out.push(s);
      return;
    }
    let at = 0;
    while (at < s.length) {
      const link = /\[([^\]\n]+)\]\(<?([^()\n<>]+(?:\([^()\n<>]*\)[^()\n<>]*)*)>?\)/.exec(s.slice(at));
      const lf = link ? asPath(safeDecode(link[2])) : null;
      const f = findPath(s, at);
      if (link && lf && (!f || at + link.index <= f.start)) {
        if (link.index) out.push(s.slice(at, at + link.index));
        out.push(file(lf, `${key}-${n++}`));
        at += link.index + link[0].length;
      } else if (f) {
        if (f.start > at) out.push(s.slice(at, f.start));
        out.push(file(f.file, `${key}-${n++}`));
        at = f.end;
      } else break;
    }
    if (at < s.length) out.push(s.slice(at));
  };
  while ((m = re.exec(text))) {
    const tok = m[0];
    const end = m.index + tok.length;
    if (paths !== "plain" && m[6]) {
      // Underscores belong to file names too: "my_long_name/a_b.md" isn't italic, and
      // "_Folder/a_b.md_" is one path in italics.
      if (/[\p{L}\p{N}/\\.]/u.test(text[m.index - 1] ?? "")) {
        re.lastIndex = m.index + 1;
        continue;
      }
      const whole = /^_([^*`\n]+?\.[A-Za-z0-9]{1,10})_(?![\p{L}\p{N}_])/u.exec(text.slice(m.index));
      const wf = whole && asPath(whole[1]);
      if (whole && wf) {
        if (m.index > last) plain(text.slice(last, m.index));
        out.push(file(wf, `${key}-${n++}`));
        last = m.index + whole[0].length;
        re.lastIndex = last;
        continue;
      }
      if (/[\p{L}\p{N}]/u.test(text[end] ?? "")) {
        re.lastIndex = m.index + 1;
        continue;
      }
    }
    if (m.index > last) plain(text.slice(last, m.index));
    const k = `${key}-${n++}`;
    if (m[1]) {
      const f = paths === "pill" ? asPath(tok.slice(1, -1)) : null;
      out.push(f ? file(f, k) : <code key={k}>{tok.slice(1, -1)}</code>);
    } else if (m[2]) {
      const label = tok.slice(1, tok.indexOf("]("));
      const href = m[3];
      out.push(
        <a key={k} href={href} onClick={(e) => (e.preventDefault(), openUrl(href))}>
          {inline(label, k)}
        </a>,
      );
    } else if (m[4]) out.push(<strong key={k}>{styled(tok.slice(2, -2), k)}</strong>);
    else if (m[5] || m[6]) out.push(<em key={k}>{styled(tok.slice(1, -1), k)}</em>);
    else if (m[7])
      out.push(
        <a key={k} href={tok} onClick={(e) => (e.preventDefault(), openUrl(tok))}>
          {tok}
        </a>,
      );
    last = end;
  }
  if (last < text.length) plain(text.slice(last));
  return out;
}

function safeDecode(s: string) {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

function table(lines: string[], key: string, paths: PathStyle) {
  const cells = (l: string) =>
    l
      .trim()
      .replace(/^\|/, "")
      .replace(/\|$/, "")
      .split("|")
      .map((c) => c.trim());
  const head = cells(lines[0]);
  const rows = lines.slice(2).map(cells);
  return (
    <div key={key} className="md-table">
      <table>
        <thead>
          <tr>
            {head.map((h, i) => (
              <th key={i}>{inline(h, `${key}h${i}`, paths)}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={i}>
              {r.map((c, j) => (
                <td key={j}>{inline(c, `${key}r${i}c${j}`, paths)}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function Markdown({ text, paths = "plain" }: { text: string; paths?: PathStyle }) {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const blocks: ReactNode[] = [];
  let i = 0;
  let k = 0;
  const key = () => `b${k++}`;
  while (i < lines.length) {
    const line = lines[i];
    if (/^\s*```/.test(line)) {
      const lang = line.trim().slice(3).trim();
      const body: string[] = [];
      i++;
      while (i < lines.length && !/^\s*```/.test(lines[i])) body.push(lines[i++]);
      i++;
      blocks.push(
        <pre key={key()} className="md-code" data-lang={lang || undefined}>
          <CopyCode text={body.join("\n")} />
          <code>{body.join("\n")}</code>
        </pre>,
      );
      continue;
    }
    const h = /^(#{1,4})\s+(.*)$/.exec(line);
    if (h) {
      const level = h[1].length;
      const Tag = (level <= 2 ? "h3" : "h4") as "h3" | "h4";
      blocks.push(<Tag key={key()}>{inline(h[2], "i", paths)}</Tag>);
      i++;
      continue;
    }
    if (/^\s*([-*_])\s*\1\s*\1[\s\-*_]*$/.test(line)) {
      blocks.push(<hr key={key()} />);
      i++;
      continue;
    }
    if (/^\s*\|.*\|\s*$/.test(line) && i + 1 < lines.length && /^\s*\|?\s*:?-{2,}/.test(lines[i + 1])) {
      const rows: string[] = [];
      while (i < lines.length && /^\s*\|.*\|\s*$/.test(lines[i])) rows.push(lines[i++]);
      blocks.push(table(rows, key(), paths));
      continue;
    }
    if (/^\s*>/.test(line)) {
      const body: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) body.push(lines[i++].replace(/^\s*>\s?/, ""));
      blocks.push(<blockquote key={key()}>{inline(body.join(" "), "i", paths)}</blockquote>);
      continue;
    }
    const li = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/.exec(line);
    if (li) {
      const ordered = /\d/.test(li[2]);
      const items: string[] = [];
      while (i < lines.length) {
        const m = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/.exec(lines[i]);
        if (m) {
          items.push(m[3]);
          i++;
        } else if (lines[i].trim() && /^\s{2,}/.test(lines[i]) && items.length) {
          items[items.length - 1] += " " + lines[i].trim();
          i++;
        } else break;
      }
      const L = ordered ? "ol" : "ul";
      blocks.push(
        <L key={key()}>
          {items.map((it, j) => (
            <li key={j}>{inline(it, `l${k}-${j}`, paths)}</li>
          ))}
        </L>,
      );
      continue;
    }
    if (!line.trim()) {
      i++;
      continue;
    }
    const para: string[] = [];
    while (i < lines.length && lines[i].trim() && !/^\s*(```|#{1,4}\s|>|([-*+]|\d+[.)])\s)/.test(lines[i])) para.push(lines[i++]);
    if (para.length === 0) {
      para.push(lines[i++]);
    }
    blocks.push(
      <p key={key()}>
        {para.map((p, j) => (
          <Fragment key={j}>
            {j > 0 && <br />}
            {inline(p, `p${k}-${j}`, paths)}
          </Fragment>
        ))}
      </p>,
    );
  }
  return <div className="md">{blocks}</div>;
}
