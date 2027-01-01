import type * as Monaco from "monaco-editor";
import type { Language, PublicQuestion } from "../../types";
import {
  JAVA_KEYWORDS,
  JAVA_SNIPPETS,
  JAVA_STDLIB,
  PYTHON_KEYWORDS,
  PYTHON_SNIPPETS,
  PYTHON_STDLIB,
  type ApiCompletion,
} from "./snippets";

let providersRegistered = false;

interface ContextRef {
  question: PublicQuestion | null;
  autocomplete: boolean;
  tabSize: number;
}

const contextRef: ContextRef = {
  question: null,
  autocomplete: true,
  tabSize: 4,
};

export function updateEditorContext(next: Partial<ContextRef>) {
  Object.assign(contextRef, next);
}

function mapKind(
  monaco: typeof Monaco,
  kind: ApiCompletion["kind"]
): Monaco.languages.CompletionItemKind {
  switch (kind) {
    case "class":
      return monaco.languages.CompletionItemKind.Class;
    case "method":
      return monaco.languages.CompletionItemKind.Method;
    case "function":
      return monaco.languages.CompletionItemKind.Function;
    case "module":
      return monaco.languages.CompletionItemKind.Module;
    case "constant":
      return monaco.languages.CompletionItemKind.Constant;
    default:
      return monaco.languages.CompletionItemKind.Keyword;
  }
}

function extractDocumentSymbols(text: string): Set<string> {
  const words = new Set<string>();
  const matches = text.match(/\b[A-Za-z_][A-Za-z0-9_]{1,}\b/g);
  if (matches) {
    for (const w of matches) {
      words.add(w);
    }
  }
  return words;
}

export function registerLanguageServices(monaco: typeof Monaco) {
  if (providersRegistered) return;
  providersRegistered = true;

  // Java Completion Provider (Keywords + Stdlib + Snippets + Symbols + Question Params)
  monaco.languages.registerCompletionItemProvider("java", {
    triggerCharacters: [".", " "],
    provideCompletionItems(model, position) {
      if (!contextRef.autocomplete) return { suggestions: [] };

      const word = model.getWordUntilPosition(position);
      const range: Monaco.IRange = {
        startLineNumber: position.lineNumber,
        endLineNumber: position.lineNumber,
        startColumn: word.startColumn,
        endColumn: word.endColumn,
      };

      const suggestions: Monaco.languages.CompletionItem[] = [];
      const seen = new Set<string>();

      for (const s of JAVA_SNIPPETS) {
        suggestions.push({
          label: { label: s.prefix, description: s.description },
          kind: monaco.languages.CompletionItemKind.Snippet,
          insertText: s.body,
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          documentation: s.description,
          range,
          sortText: `0_${s.prefix}`,
        });
      }

      for (const item of JAVA_STDLIB) {
        seen.add(item.label);
        suggestions.push({
          label: item.label,
          kind: mapKind(monaco, item.kind),
          detail: item.detail,
          documentation: item.documentation,
          insertText: item.insertText,
          insertTextRules: item.isSnippet
            ? monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet
            : undefined,
          range,
          sortText: `1_${item.label}`,
        });
      }

      for (const kw of JAVA_KEYWORDS) {
        if (seen.has(kw)) continue;
        seen.add(kw);
        suggestions.push({
          label: kw,
          kind: monaco.languages.CompletionItemKind.Keyword,
          insertText: kw,
          range,
          sortText: `2_${kw}`,
        });
      }

      if (contextRef.question) {
        const q = contextRef.question;
        if (!seen.has(q.className)) {
          seen.add(q.className);
          suggestions.push({
            label: q.className,
            kind: monaco.languages.CompletionItemKind.Class,
            detail: "Required solution class",
            insertText: q.className,
            range,
            sortText: `0_${q.className}`,
          });
        }
        for (const p of q.inputs) {
          if (!seen.has(p.name)) {
            seen.add(p.name);
            suggestions.push({
              label: p.name,
              kind: monaco.languages.CompletionItemKind.Variable,
              detail: `Parameter (${p.dataType})`,
              insertText: p.name,
              range,
              sortText: `0_${p.name}`,
            });
          }
        }
      }

      const symbols = extractDocumentSymbols(model.getValue());
      for (const sym of symbols) {
        if (seen.has(sym) || sym === word.word) continue;
        suggestions.push({
          label: sym,
          kind: monaco.languages.CompletionItemKind.Text,
          insertText: sym,
          range,
          sortText: `3_${sym}`,
        });
      }

      return { suggestions };
    },
  });

  // Python Completion Provider
  monaco.languages.registerCompletionItemProvider("python", {
    triggerCharacters: [".", " "],
    provideCompletionItems(model, position) {
      if (!contextRef.autocomplete) return { suggestions: [] };

      const word = model.getWordUntilPosition(position);
      const range: Monaco.IRange = {
        startLineNumber: position.lineNumber,
        endLineNumber: position.lineNumber,
        startColumn: word.startColumn,
        endColumn: word.endColumn,
      };

      const suggestions: Monaco.languages.CompletionItem[] = [];
      const seen = new Set<string>();

      for (const s of PYTHON_SNIPPETS) {
        suggestions.push({
          label: { label: s.prefix, description: s.description },
          kind: monaco.languages.CompletionItemKind.Snippet,
          insertText: s.body,
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          documentation: s.description,
          range,
          sortText: `0_${s.prefix}`,
        });
      }

      for (const item of PYTHON_STDLIB) {
        seen.add(item.label);
        suggestions.push({
          label: item.label,
          kind: mapKind(monaco, item.kind),
          detail: item.detail,
          documentation: item.documentation,
          insertText: item.insertText,
          insertTextRules: item.isSnippet
            ? monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet
            : undefined,
          range,
          sortText: `1_${item.label}`,
        });
      }

      for (const kw of PYTHON_KEYWORDS) {
        if (seen.has(kw)) continue;
        seen.add(kw);
        suggestions.push({
          label: kw,
          kind: monaco.languages.CompletionItemKind.Keyword,
          insertText: kw,
          range,
          sortText: `2_${kw}`,
        });
      }

      if (contextRef.question) {
        const q = contextRef.question;
        for (const p of q.inputs) {
          if (!seen.has(p.name)) {
            seen.add(p.name);
            suggestions.push({
              label: p.name,
              kind: monaco.languages.CompletionItemKind.Variable,
              detail: `Parameter (${p.dataType})`,
              insertText: p.name,
              range,
              sortText: `0_${p.name}`,
            });
          }
        }
      }

      const symbols = extractDocumentSymbols(model.getValue());
      for (const sym of symbols) {
        if (seen.has(sym) || sym === word.word) continue;
        suggestions.push({
          label: sym,
          kind: monaco.languages.CompletionItemKind.Text,
          insertText: sym,
          range,
          sortText: `3_${sym}`,
        });
      }

      return { suggestions };
    },
  });

  // Document Formatter for Java (brace-aware indentation cleanup)
  monaco.languages.registerDocumentFormattingEditProvider("java", {
    provideDocumentFormattingEdits(model, options) {
      const formatted = formatJavaCode(model.getValue(), options.tabSize || contextRef.tabSize);
      return [
        {
          range: model.getFullModelRange(),
          text: formatted,
        },
      ];
    },
  });

  // Document Formatter for Python (normalizes trailing spaces, tabs -> spaces)
  monaco.languages.registerDocumentFormattingEditProvider("python", {
    provideDocumentFormattingEdits(model, options) {
      const formatted = formatPythonCode(model.getValue(), options.tabSize || contextRef.tabSize);
      return [
        {
          range: model.getFullModelRange(),
          text: formatted,
        },
      ];
    },
  });
}

export function formatJavaCode(code: string, tabSize = 4): string {
  const indentUnit = " ".repeat(tabSize);
  const lines = code.replace(/\r\n/g, "\n").split("\n");
  let level = 0;
  const out: string[] = [];

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (trimmed.length === 0) {
      out.push("");
      continue;
    }
    const startsClosing =
      trimmed.startsWith("}") || trimmed.startsWith(")") || trimmed.startsWith("]");
    const effective = startsClosing ? Math.max(0, level - 1) : level;
    out.push(indentUnit.repeat(effective) + trimmed);

    // Count net brace delta ignoring string/char literals and // comments
    let inStr: string | null = null;
    for (let i = 0; i < trimmed.length; i++) {
      const c = trimmed[i];
      const next = trimmed[i + 1];
      if (!inStr && c === "/" && next === "/") break;
      if (inStr) {
        if (c === "\\") {
          i++;
        } else if (c === inStr) {
          inStr = null;
        }
        continue;
      }
      if (c === '"' || c === "'") {
        inStr = c;
      } else if (c === "{") {
        level++;
      } else if (c === "}") {
        level = Math.max(0, level - 1);
      }
    }
  }
  return out.join("\n").replace(/\n{3,}/g, "\n\n").trimEnd() + "\n";
}

export function formatPythonCode(code: string, tabSize = 4): string {
  const spaces = " ".repeat(tabSize);
  const lines = code.replace(/\r\n/g, "\n").split("\n");
  const cleaned = lines.map((line) => {
    const leadingTabs = line.match(/^\t+/)?.[0] ?? "";
    const rest = line.slice(leadingTabs.length).replace(/\s+$/, "");
    return spaces.repeat(leadingTabs.length) + rest;
  });
  return cleaned.join("\n").replace(/\n{3,}/g, "\n\n").trimEnd() + "\n";
}

/**
 * Lightweight offline static diagnostics (brackets, quotes, Python tabs/colons).
 */
export function computeDiagnostics(
  monaco: typeof Monaco,
  model: Monaco.editor.ITextModel,
  language: Language,
  question: PublicQuestion | null
): Monaco.editor.IMarkerData[] {
  const code = model.getValue();
  const markers: Monaco.editor.IMarkerData[] = [];
  const stack: { ch: string; line: number; col: number }[] = [];
  const pairs: Record<string, string> = { "(": ")", "[": "]", "{": "}" };
  const closing = new Set([")", "]", "}"]);

  const lines = code.split("\n");
  let inBlockComment = false;

  for (let l = 0; l < lines.length; l++) {
    const line = lines[l];
    let inStr: string | null = null;

    if (language === "python" && /^\t+ +|^ +\t+/.test(line)) {
      markers.push({
        severity: monaco.MarkerSeverity.Error,
        message: "Mixed tabs and spaces in indentation.",
        startLineNumber: l + 1,
        startColumn: 1,
        endLineNumber: l + 1,
        endColumn: Math.max(2, line.search(/\S/) + 1),
      });
    }

    for (let c = 0; c < line.length; c++) {
      const ch = line[c];
      const next = line[c + 1];

      if (language === "java") {
        if (inBlockComment) {
          if (ch === "*" && next === "/") {
            inBlockComment = false;
            c++;
          }
          continue;
        }
        if (!inStr && ch === "/" && next === "*") {
          inBlockComment = true;
          c++;
          continue;
        }
        if (!inStr && ch === "/" && next === "/") break;
      } else if (!inStr && ch === "#") {
        break;
      }

      if (inStr) {
        if (ch === "\\") {
          c++;
        } else if (ch === inStr) {
          inStr = null;
        }
        continue;
      }

      if (ch === '"' || ch === "'") {
        // Ignore Python triple quotes quickly
        if (language === "python" && line.slice(c, c + 3) === ch.repeat(3)) {
          break;
        }
        inStr = ch;
        continue;
      }

      if (pairs[ch]) {
        stack.push({ ch, line: l + 1, col: c + 1 });
      } else if (closing.has(ch)) {
        const top = stack.pop();
        if (!top || pairs[top.ch] !== ch) {
          markers.push({
            severity: monaco.MarkerSeverity.Error,
            message: `Unmatched '${ch}'.`,
            startLineNumber: l + 1,
            startColumn: c + 1,
            endLineNumber: l + 1,
            endColumn: c + 2,
          });
        }
      }
    }

    if (
      language === "python" &&
      /^\s*(def|class|if|elif|else|for|while|try|except|finally|with)\b/.test(line) &&
      !line.trim().endsWith(":") &&
      !line.includes("#") &&
      !line.trim().endsWith("\\") &&
      !line.trim().endsWith(",") &&
      !line.trim().endsWith("(")
    ) {
      markers.push({
        severity: monaco.MarkerSeverity.Warning,
        message: "Expected ':' at end of Python compound statement.",
        startLineNumber: l + 1,
        startColumn: 1,
        endLineNumber: l + 1,
        endColumn: line.length + 1,
      });
    }
  }

  for (const open of stack) {
    markers.push({
      severity: monaco.MarkerSeverity.Error,
      message: `Unclosed '${open.ch}'.`,
      startLineNumber: open.line,
      startColumn: open.col,
      endLineNumber: open.line,
      endColumn: open.col + 1,
    });
  }

  if (question && code.trim().length > 0 && !code.includes(question.className)) {
    markers.push({
      severity: monaco.MarkerSeverity.Warning,
      message: `Required class '${question.className}' was not found in your solution.`,
      startLineNumber: 1,
      startColumn: 1,
      endLineNumber: 1,
      endColumn: 2,
    });
  }

  return markers;
}

/**
 * Builds a Monaco theme strictly from the active CSS variables in :root / [data-theme].
 */
export function applyVexelMonacoTheme(monaco: typeof Monaco, isDark: boolean) {
  const styles = getComputedStyle(document.documentElement);
  const v = (name: string) => styles.getPropertyValue(name).trim();

  monaco.editor.defineTheme("vexel-dynamic", {
    base: isDark ? "vs-dark" : "vs",
    inherit: true,
    rules: [
      { token: "keyword", foreground: stripHash(v("--syntax-keyword")) },
      { token: "string", foreground: stripHash(v("--syntax-string")) },
      { token: "number", foreground: stripHash(v("--syntax-number")) },
      { token: "comment", foreground: stripHash(v("--syntax-comment")), fontStyle: "italic" },
      { token: "type", foreground: stripHash(v("--syntax-type")) },
      { token: "type.identifier", foreground: stripHash(v("--syntax-type")) },
      { token: "identifier", foreground: stripHash(v("--foreground")) },
    ],
    colors: {
      "editor.background": v("--surface"),
      "editor.foreground": v("--foreground"),
      "editorLineNumber.foreground": v("--muted-foreground"),
      "editorLineNumber.activeForeground": v("--foreground"),
      "editor.lineHighlightBackground": v("--surface-elevated"),
      "editor.selectionBackground": v("--editor-selection"),
      "editorCursor.foreground": v("--primary"),
      "editorGutter.background": v("--surface"),
      "editorWidget.background": v("--surface-elevated"),
      "editorWidget.border": v("--editor-border"),
      "editorSuggestWidget.background": v("--surface-elevated"),
      "editorSuggestWidget.border": v("--editor-border"),
      "editorSuggestWidget.selectedBackground": v("--surface-active"),
    },
  });
  monaco.editor.setTheme("vexel-dynamic");
}

function stripHash(hex: string): string {
  return hex.startsWith("#") ? hex.slice(1) : hex;
}
