import React, { useEffect, useRef } from "react";
import Editor, { loader, type OnMount } from "@monaco-editor/react";
import * as monaco from "monaco-editor";
import {
  AlertTriangle,
  Check,
  Loader2,
  Play,
  RotateCcw,
  Send,
  Sparkles,
  Circle,
} from "lucide-react";
import type {
  AppSettings,
  DependencyReport,
  Language,
  PublicQuestion,
  SaveStatus,
} from "../../types";
import {
  applyVexelMonacoTheme,
  computeDiagnostics,
  registerLanguageServices,
  updateEditorContext,
} from "./languageServices";
import { isLightTheme } from "../../styles/themes";
import { modKey } from "../../utils/formatters";

// Bundle Monaco locally — zero internet connection required
loader.config({ monaco });

interface CodeEditorProps {
  question: PublicQuestion;
  language: Language;
  code: string;
  saveStatus: SaveStatus;
  settings: AppSettings;
  dependencies: DependencyReport | null;
  isRunning: boolean;
  isSubmitting: boolean;
  onChangeCode: (value: string) => void;
  onChangeLanguage: (lang: Language) => void;
  onSaveNow: () => void;
  onResetTemplate: () => void;
  onRun: () => void;
  onSubmit: () => void;
  onOpenDependencies: () => void;
  onOpenSettings: () => void;
}

export const CodeEditor: React.FC<CodeEditorProps> = ({
  question,
  language,
  code,
  saveStatus,
  settings,
  dependencies,
  isRunning,
  isSubmitting,
  onChangeCode,
  onChangeLanguage,
  onSaveNow,
  onResetTemplate,
  onRun,
  onSubmit,
  onOpenDependencies,
  onOpenSettings,
}) => {
  const editorRef = useRef<monaco.editor.IStandaloneCodeEditor | null>(null);
  const monacoRef = useRef<typeof monaco | null>(null);
  const handlersRef = useRef({ onSaveNow, onRun, onSubmit, onOpenSettings });
  handlersRef.current = { onSaveNow, onRun, onSubmit, onOpenSettings };

  const runtimeReady =
    !dependencies ||
    (language === "java" ? dependencies.javaReady : dependencies.pythonReady);

  useEffect(() => {
    updateEditorContext({
      question,
      autocomplete: settings.autocomplete,
      tabSize: settings.tabSize,
    });
  }, [question, settings.autocomplete, settings.tabSize]);

  useEffect(() => {
    if (monacoRef.current) {
      applyVexelMonacoTheme(monacoRef.current, !isLightTheme(settings.theme));
    }
  }, [settings.theme]);

  // Run lightweight offline diagnostics on code / language / question changes
  useEffect(() => {
    const ed = editorRef.current;
    const m = monacoRef.current;
    if (!ed || !m) return;
    const model = ed.getModel();
    if (!model) return;
    const timer = window.setTimeout(() => {
      const markers = computeDiagnostics(m, model, language, question);
      m.editor.setModelMarkers(model, "vexel-diagnostics", markers);
    }, 280);
    return () => window.clearTimeout(timer);
  }, [code, language, question]);

  const handleMount: OnMount = (editor, monacoInstance) => {
    editorRef.current = editor;
    monacoRef.current = monacoInstance;

    registerLanguageServices(monacoInstance);
    applyVexelMonacoTheme(monacoInstance, !isLightTheme(settings.theme));

    // IDE keyboard bindings inside Monaco
    editor.addCommand(monacoInstance.KeyMod.CtrlCmd | monacoInstance.KeyCode.KeyS, () => {
      handlersRef.current.onSaveNow();
    });
    editor.addCommand(monacoInstance.KeyMod.CtrlCmd | monacoInstance.KeyCode.Enter, () => {
      handlersRef.current.onRun();
    });
    editor.addCommand(
      monacoInstance.KeyMod.CtrlCmd | monacoInstance.KeyMod.Shift | monacoInstance.KeyCode.Enter,
      () => {
        handlersRef.current.onSubmit();
      }
    );
    editor.addCommand(
      monacoInstance.KeyMod.CtrlCmd | monacoInstance.KeyCode.Comma,
      () => {
        handlersRef.current.onOpenSettings();
      }
    );

    const model = editor.getModel();
    if (model) {
      const markers = computeDiagnostics(monacoInstance, model, language, question);
      monacoInstance.editor.setModelMarkers(model, "vexel-diagnostics", markers);
    }
  };

  const handleFormat = () => {
    editorRef.current?.getAction("editor.action.formatDocument")?.run();
  };

  const busy = isRunning || isSubmitting;

  return (
    <div className="flex flex-col h-full min-h-0 bg-surface">
      {/* Editor Toolbar — clean underline language tabs & minimal controls */}
      <div className="h-9 flex items-center justify-between gap-2 px-3 border-b border-border bg-surface shrink-0">
        <div className="flex items-center gap-3 min-w-0 h-full">
          {/* Underline Language Tabs (zero nested pill box) */}
          <div className="flex items-center h-full gap-1">
            <button
              type="button"
              onClick={() => onChangeLanguage("java")}
              className={`h-full px-2.5 text-[12px] font-medium border-b-2 transition-colors ${
                language === "java"
                  ? "border-primary text-foreground-strong"
                  : "border-transparent text-muted hover:text-foreground"
              }`}
            >
              Java
            </button>
            <button
              type="button"
              onClick={() => onChangeLanguage("python")}
              className={`h-full px-2.5 text-[12px] font-medium border-b-2 transition-colors ${
                language === "python"
                  ? "border-primary text-foreground-strong"
                  : "border-transparent text-muted hover:text-foreground"
              }`}
            >
              Python
            </button>
          </div>

          <span className="w-px h-3.5 bg-border shrink-0" aria-hidden="true" />

          {/* Quiet save status indicator */}
          <div className="flex items-center gap-1.5 text-[11px] text-muted-foreground whitespace-nowrap">
            {saveStatus === "saving" && (
              <>
                <Loader2 className="w-3 h-3 animate-spin text-info" />
                <span>Saving…</span>
              </>
            )}
            {saveStatus === "saved" && (
              <>
                <Check className="w-3 h-3 text-muted-foreground" />
                <span>Saved</span>
              </>
            )}
            {saveStatus === "unsaved" && (
              <>
                <Circle className="w-1.5 h-1.5 fill-warning text-warning" />
                <span className="text-muted">Unsaved</span>
              </>
            )}
            {saveStatus === "error" && (
              <>
                <AlertTriangle className="w-3 h-3 text-error" />
                <span className="text-error">Save failed</span>
              </>
            )}
          </div>
        </div>

        {/* Actions */}
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={handleFormat}
            title="Format"
            aria-label="Format"
            className="flex items-center justify-center w-7 h-7 text-muted hover:text-foreground-strong hover:bg-surface-hover rounded transition-colors"
          >
            <Sparkles className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>

          <button
            type="button"
            onClick={onResetTemplate}
            title="Reset"
            aria-label="Reset"
            className="flex items-center justify-center w-7 h-7 text-muted hover:text-foreground-strong hover:bg-surface-hover rounded transition-colors"
          >
            <RotateCcw className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>

          <span className="w-px h-3.5 bg-border mx-1" aria-hidden="true" />

          <button
            type="button"
            onClick={onRun}
            disabled={busy || !runtimeReady}
            title={
              runtimeReady
                ? `Run public examples (${modKey}+Enter)`
                : `${language === "java" ? "Java" : "Python"} runtime is missing`
            }
            className="flex items-center gap-1.5 px-2.5 py-1 text-[12px] font-medium rounded bg-surface-elevated hover:bg-surface-hover text-foreground disabled:opacity-45 disabled:cursor-not-allowed transition-colors"
          >
            {isRunning ? (
              <Loader2 className="w-3 h-3 animate-spin text-primary" />
            ) : (
              <Play className="w-3 h-3 text-foreground" strokeWidth={1.75} />
            )}
            <span>Run</span>
          </button>

          <button
            type="button"
            onClick={onSubmit}
            disabled={busy || !runtimeReady}
            title={
              runtimeReady
                ? `Submit against hidden testcases (${modKey}+Shift+Enter)`
                : `${language === "java" ? "Java" : "Python"} runtime is missing`
            }
            className="flex items-center gap-1.5 px-3 py-1 text-[12px] font-medium rounded bg-primary hover:bg-primary-hover text-primary-foreground disabled:opacity-45 disabled:cursor-not-allowed transition-colors"
          >
            {isSubmitting ? (
              <Loader2 className="w-3 h-3 animate-spin" />
            ) : (
              <Send className="w-3 h-3" strokeWidth={1.75} />
            )}
            <span>Submit</span>
          </button>
        </div>
      </div>

      {/* Missing runtime warning banner (never blocks editing) */}
      {!runtimeReady && (
        <div className="flex items-center justify-between gap-3 px-3 py-2 bg-warning-soft border-b border-border text-xs shrink-0">
          <div className="flex items-center gap-2 text-warning min-w-0">
            <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
            <span className="truncate">
              {language === "java"
                ? "Java JDK/JRE not detected — editing works, execution is disabled for Java."
                : "Python 3 not detected — editing works, execution is disabled for Python."}
            </span>
          </div>
          <button
            type="button"
            onClick={onOpenDependencies}
            className="px-2.5 py-1 rounded bg-warning text-background font-semibold shrink-0 hover:opacity-90 transition-opacity"
          >
            Setup Runtime
          </button>
        </div>
      )}

      {/* Monaco Editor Canvas */}
      <div className="flex-1 min-h-0">
        <Editor
          height="100%"
          language={language}
          value={code}
          onChange={(val) => onChangeCode(val ?? "")}
          onMount={handleMount}
          theme="vexel-dynamic"
          options={{
            fontSize: settings.fontSize,
            lineHeight: Math.round(settings.fontSize * 1.6),
            fontFamily: "var(--font-mono)",
            fontLigatures: false,
            tabSize: settings.tabSize,
            insertSpaces: true,
            detectIndentation: false,
            wordWrap: settings.wordWrap ? "on" : "off",
            minimap: { enabled: settings.minimap },
            automaticLayout: true,
            scrollBeyondLastLine: false,
            bracketPairColorization: { enabled: true },
            matchBrackets: "always",
            autoIndent: "full",
            autoClosingBrackets: "always",
            autoClosingQuotes: "always",
            formatOnPaste: settings.autoFormat,
            formatOnType: false,
            quickSuggestions: settings.autocomplete
              ? { other: true, comments: false, strings: false }
              : false,
            suggestOnTriggerCharacters: settings.autocomplete,
            parameterHints: { enabled: settings.autocomplete },
            snippetSuggestions: settings.autocomplete ? "inline" : "none",
            wordBasedSuggestions: settings.autocomplete ? "matchingDocuments" : "off",
            smoothScrolling: true,
            cursorBlinking: "smooth",
            cursorSmoothCaretAnimation: "on",
            padding: { top: 12, bottom: 12 },
            renderLineHighlight: "line",
          }}
        />
      </div>
    </div>
  );
};
