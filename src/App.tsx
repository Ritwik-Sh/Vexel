import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "./services/api";
import type {
  AppSettings,
  CommandPaletteAction,
  DependencyReport,
  Language,
  QuizState,
  RunExamplesResponse,
  SaveStatus,
  SubmissionHistoryItem,
  SubmitSolutionResponse,
  ValidationErrorItem,
} from "./types";
import { generateTemplate } from "./utils/templates";
import { formatClock, isMac, modKey } from "./utils/formatters";
import { VexelLogo } from "./components/Common/VexelLogo";
import { ConfirmDialog, Modal } from "./components/Common/Modal";
import { CommandPalette } from "./components/Common/CommandPalette";
import { ImportScreen } from "./components/Common/ImportScreen";
import { ReadyToStartScreen } from "./components/Common/ReadyToStartScreen";
import { Navbar } from "./components/Navbar/Navbar";
import { QuestionSidebar } from "./components/Sidebar/QuestionSidebar";
import { QuestionPanel } from "./components/QuestionPanel/QuestionPanel";
import { CodeEditor } from "./components/Editor/CodeEditor";
import { ResultsPanel, type ResultsTab } from "./components/ResultsPanel/ResultsPanel";
import { SettingsModal } from "./components/Settings/SettingsModal";
import { DependencyPanel } from "./components/DependencyManager/DependencyPanel";

const DEFAULT_SETTINGS: AppSettings = {
  theme: "tokyo-night",
  autocomplete: true,
  autoFormat: true,
  fontSize: 14,
  tabSize: 4,
  wordWrap: false,
  minimap: false,
  fullscreenLocked: false,
  startupFullscreen: false,
  confirmBeforeReset: true,
  methodName: "solve",
  customJavaPath: "",
  customJavacPath: "",
  customPythonPath: "",
};

export default function App() {
  const [booting, setBooting] = useState(true);
  const [quizState, setQuizState] = useState<QuizState | null>(null);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [dependencies, setDependencies] = useState<DependencyReport | null>(null);

  const [importErrors, setImportErrors] = useState<ValidationErrorItem[]>([]);
  const [isImporting, setIsImporting] = useState(false);
  const [isStartingQuiz, setIsStartingQuiz] = useState(false);

  // Active editor buffer & autosave
  const [code, setCode] = useState("");
  const [saveStatus, setSaveStatus] = useState<SaveStatus>("saved");
  const saveTimerRef = useRef<number | null>(null);
  const dirtyRef = useRef(false);
  const activeDraftKeyRef = useRef<{ q: number; lang: Language } | null>(null);
  const codeRef = useRef("");
  codeRef.current = code;

  // Execution results
  const [resultsTab, setResultsTab] = useState<ResultsTab>("run");
  const [runResultsMap, setRunResultsMap] = useState<Record<number, RunExamplesResponse>>({});
  const [submitResultsMap, setSubmitResultsMap] = useState<Record<number, SubmitSolutionResponse>>({});
  const [historyMap, setHistoryMap] = useState<Record<number, SubmissionHistoryItem[]>>({});
  const [isRunning, setIsRunning] = useState(false);
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [execError, setExecError] = useState<string | null>(null);

  // Modals & UI chrome
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsUnlocked, setSettingsUnlocked] = useState(false);
  const [depsModalOpen, setDepsModalOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [resetConfirmOpen, setResetConfirmOpen] = useState(false);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  // Timers (pause-aware: anchored to backend elapsedMs + local session delta)
  const [nowMs, setNowMs] = useState(() => Date.now());
  const timerAnchorRef = useRef<{ baseElapsedMs: number; fetchedAtLocalMs: number }>({
    baseElapsedMs: 0,
    fetchedAtLocalMs: Date.now(),
  });

  const applyQuizState = useCallback((next: QuizState) => {
    timerAnchorRef.current = {
      baseElapsedMs: next.elapsedMs,
      fetchedAtLocalMs: Date.now(),
    };
    setNowMs(Date.now());
    setQuizState(next);
  }, []);

  // Resizable panel dimensions
  const [sidebarWidth, setSidebarWidth] = useState(248);
  const [questionRatio, setQuestionRatio] = useState(0.42);
  const [resultsHeight, setResultsHeight] = useState(250);
  const [dragging, setDragging] = useState<"sidebar" | "split" | "results" | null>(null);
  const workspaceRef = useRef<HTMLDivElement>(null);
  const editorColumnRef = useRef<HTMLDivElement>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast((curr) => (curr === msg ? null : curr)), 2600);
  }, []);

  // Apply theme attribute to <html> whenever settings.theme changes
  useEffect(() => {
    document.documentElement.setAttribute("data-theme", settings.theme);
  }, [settings.theme]);

  // Refresh dependency report
  const refreshDependencies = useCallback(async () => {
    try {
      const report = await api.detectDependencies();
      setDependencies(report);
    } catch {
      // Keep UI usable even if detection errors transiently
    }
  }, []);

  // Load draft for (questionIndex, language)
  const loadDraft = useCallback(
    async (state: QuizState, qIdx: number, lang: Language, appSettings: AppSettings) => {
      const q = state.questions[qIdx];
      if (!q) return;
      if (saveTimerRef.current) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      dirtyRef.current = false;
      activeDraftKeyRef.current = { q: qIdx, lang };
      const saved = await api.getCodeDraft(qIdx, lang);
      if (saved !== null && saved !== undefined) {
        setCode(saved);
      } else {
        setCode(generateTemplate(q, lang, appSettings.methodName));
      }
      setSaveStatus("saved");
    },
    []
  );

  // Flush pending autosave immediately
  const flushSave = useCallback(async () => {
    if (saveTimerRef.current) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    const key = activeDraftKeyRef.current;
    if (!key) return;
    setSaveStatus("saving");
    try {
      await api.saveCodeDraft(key.q, key.lang, codeRef.current);
      dirtyRef.current = false;
      setSaveStatus("saved");
    } catch {
      setSaveStatus("error");
    }
  }, []);

  // Load submission history for current question
  const refreshHistory = useCallback(async (qIdx: number) => {
    try {
      const list = await api.getSubmissionHistory(qIdx);
      setHistoryMap((prev) => ({ ...prev, [qIdx]: list }));
    } catch {
      // Ignore transient errors
    }
  }, []);

  // Initial bootstrap
  useEffect(() => {
    let mounted = true;
    (async () => {
      try {
        const [qState, sData, unlocked] = await Promise.all([
          api.getQuizState(),
          api.getAppSettings(),
          api.isSettingsUnlocked(),
        ]);
        if (!mounted) return;
        applyQuizState(qState);
        setSettings(sData);
        setSettingsUnlocked(unlocked);
        if (qState.hasPack) {
          await loadDraft(qState, qState.currentQuestionIndex, qState.selectedLanguage, sData);
          refreshHistory(qState.currentQuestionIndex);
        }
        try {
          const fs = await getCurrentWindow().isFullscreen();
          if (mounted) setIsFullscreen(fs);
        } catch {
          // Ignore in non-Tauri preview
        }
      } finally {
        if (mounted) setBooting(false);
        refreshDependencies();
      }
    })();
    return () => {
      mounted = false;
    };
  }, [applyQuizState, loadDraft, refreshDependencies, refreshHistory]);

  // 1-second timer tick for live clock + elapsed + bonus countdown
  useEffect(() => {
    const id = window.setInterval(() => {
      setNowMs(Date.now());
    }, 1000);
    return () => window.clearInterval(id);
  }, []);

  // Checkpoint elapsed time every 10 seconds while running so even a hard kill preserves it
  useEffect(() => {
    if (!quizState?.hasPack || !quizState.quizStarted) return;
    const id = window.setInterval(() => {
      api.checkpointTimer().catch(() => {});
    }, 10_000);
    return () => window.clearInterval(id);
  }, [quizState?.hasPack, quizState?.quizStarted]);

  const handleCloseSettings = useCallback(() => {
    setSettingsOpen(false);
    setSettingsUnlocked((wasUnlocked) => {
      if (wasUnlocked) {
        api.lockSettings().catch(() => {});
      }
      return false;
    });
  }, []);

  // Sync fullscreen indicator with native window state (Rust handles locked fullscreen natively)
  useEffect(() => {
    setIsFullscreen((prev) => (settings.fullscreenLocked ? true : prev));
    const win = getCurrentWindow();
    let unlisten: (() => void) | null = null;
    win
      .onResized(() => {
        win
          .isFullscreen()
          .then((fs) => setIsFullscreen(fs || settings.fullscreenLocked))
          .catch(() => {});
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    if (!settings.fullscreenLocked) {
      win
        .isFullscreen()
        .then(setIsFullscreen)
        .catch(() => {});
    }
    return () => {
      if (unlisten) unlisten();
    };
  }, [settings.fullscreenLocked]);

  // Autosave on page hide / close
  useEffect(() => {
    const handler = () => {
      if (dirtyRef.current) {
        flushSave();
      }
    };
    window.addEventListener("beforeunload", handler);
    return () => window.removeEventListener("beforeunload", handler);
  }, [flushSave]);

  const handleCodeChange = useCallback(
    (next: string) => {
      setCode(next);
      dirtyRef.current = true;
      setSaveStatus("unsaved");
      if (saveTimerRef.current) {
        window.clearTimeout(saveTimerRef.current);
      }
      saveTimerRef.current = window.setTimeout(() => {
        flushSave();
      }, 600);
    },
    [flushSave]
  );

  const handleSelectQuestion = useCallback(
    async (index: number) => {
      if (!quizState || !quizState.hasPack) return;
      if (index < 0 || index >= quizState.questions.length) return;
      if (index === quizState.currentQuestionIndex) return;
      if (dirtyRef.current) {
        await flushSave();
      }
      setExecError(null);
      await api.setCurrentQuestion(index);
      const updated = { ...quizState, currentQuestionIndex: index };
      setQuizState(updated);
      await loadDraft(updated, index, updated.selectedLanguage, settings);
      refreshHistory(index);
    },
    [quizState, flushSave, loadDraft, settings, refreshHistory]
  );

  const handleChangeLanguage = useCallback(
    async (lang: Language) => {
      if (!quizState || !quizState.hasPack) return;
      if (lang === quizState.selectedLanguage) return;
      if (dirtyRef.current) {
        await flushSave();
      }
      await api.setSelectedLanguage(lang);
      const updated = { ...quizState, selectedLanguage: lang };
      setQuizState(updated);
      await loadDraft(updated, updated.currentQuestionIndex, lang, settings);
    },
    [quizState, flushSave, loadDraft, settings]
  );

  const handleConfirmResetTemplate = useCallback(async () => {
    setResetConfirmOpen(false);
    if (!quizState || !quizState.hasPack) return;
    const q = quizState.questions[quizState.currentQuestionIndex];
    if (!q) return;
    await api.resetCodeDraft(quizState.currentQuestionIndex, quizState.selectedLanguage);
    const tpl = generateTemplate(q, quizState.selectedLanguage, settings.methodName);
    setCode(tpl);
    dirtyRef.current = false;
    setSaveStatus("saved");
    showToast("Code reset to default template.");
  }, [quizState, settings.methodName, showToast]);

  const handleRun = useCallback(async () => {
    if (!quizState || !quizState.hasPack || isRunning || isSubmitting) return;
    const qIdx = quizState.currentQuestionIndex;
    const lang = quizState.selectedLanguage;
    await flushSave();
    setExecError(null);
    setResultsTab("run");
    setIsRunning(true);
    try {
      const res = await api.runExamples(qIdx, lang, codeRef.current);
      setRunResultsMap((prev) => ({ ...prev, [qIdx]: res }));
    } catch (err) {
      setExecError(String(err));
    } finally {
      setIsRunning(false);
    }
  }, [quizState, isRunning, isSubmitting, flushSave]);

  const handleSubmit = useCallback(async () => {
    if (!quizState || !quizState.hasPack || isRunning || isSubmitting) return;
    const qIdx = quizState.currentQuestionIndex;
    const lang = quizState.selectedLanguage;
    await flushSave();
    setExecError(null);
    setResultsTab("submit");
    setIsSubmitting(true);
    try {
      const res = await api.submitSolution(qIdx, lang, codeRef.current);
      setSubmitResultsMap((prev) => ({ ...prev, [qIdx]: res }));
      const freshState = await api.getQuizState();
      applyQuizState(freshState);
      refreshHistory(qIdx);
    } catch (err) {
      setExecError(String(err));
    } finally {
      setIsSubmitting(false);
    }
  }, [applyQuizState, quizState, isRunning, isSubmitting, flushSave, refreshHistory]);

  const handleStartQuiz = useCallback(async () => {
    setIsStartingQuiz(true);
    try {
      const startedState = await api.startQuiz();
      applyQuizState(startedState);
      await loadDraft(
        startedState,
        startedState.currentQuestionIndex,
        startedState.selectedLanguage,
        settings
      );
      refreshHistory(startedState.currentQuestionIndex);
    } catch (err) {
      showToast(String(err));
    } finally {
      setIsStartingQuiz(false);
    }
  }, [applyQuizState, loadDraft, refreshHistory, settings, showToast]);

  const handleImportJson = useCallback(async () => {
    try {
      const selected = await openFileDialog({
        multiple: false,
        title: "Select VEXEL Question Pack JSON",
        filters: [{ name: "JSON Question Pack", extensions: ["json"] }],
      });
      if (!selected || typeof selected !== "string") return;
      setIsImporting(true);
      setImportErrors([]);
      const res = await api.importQuestionPack(selected, false);
      if (res.ok && res.state) {
        applyQuizState(res.state);
        setRunResultsMap({});
        setSubmitResultsMap({});
        setHistoryMap({});
        handleCloseSettings();
        await loadDraft(
          res.state,
          res.state.currentQuestionIndex,
          res.state.selectedLanguage,
          settings
        );
        refreshHistory(res.state.currentQuestionIndex);
        showToast(`Loaded "${res.state.name}" — click Start Quiz when ready.`);
      } else {
        setImportErrors(res.errors);
        if (quizState?.hasPack) {
          showToast(res.errors[0]?.message ?? "Invalid JSON question pack.");
        }
      }
    } catch (err) {
      setImportErrors([{ path: "file", message: String(err) }]);
    } finally {
      setIsImporting(false);
    }
  }, [applyQuizState, handleCloseSettings, loadDraft, quizState?.hasPack, refreshHistory, settings, showToast]);

  const handleToggleFullscreen = useCallback(async () => {
    if (settings.fullscreenLocked) {
      showToast("Fullscreen is locked. Unlock it inside Settings → Window.");
      return;
    }
    try {
      const win = getCurrentWindow();
      const next = !(await win.isFullscreen());
      await win.setFullscreen(next);
      setIsFullscreen(next);
    } catch {
      showToast("Fullscreen toggle unavailable in this window.");
    }
  }, [settings.fullscreenLocked, showToast]);

  // Global keyboard shortcuts (capture phase so Ctrl/Cmd+, works everywhere)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const primary = isMac ? e.metaKey : e.ctrlKey;

      if (e.key === "F11") {
        e.preventDefault();
        handleToggleFullscreen();
        return;
      }

      // Block macOS native fullscreen toggle (Ctrl+Cmd+F), minimize (Cmd+M), and hide (Cmd+H) while locked
      if (settings.fullscreenLocked && isMac) {
        if (e.metaKey && e.ctrlKey && e.key.toLowerCase() === "f") {
          e.preventDefault();
          e.stopPropagation();
          showToast("Fullscreen is locked. Unlock it inside Settings → Window.");
          return;
        }
        if (e.metaKey && !e.shiftKey && !e.altKey && !e.ctrlKey && e.key.toLowerCase() === "m") {
          e.preventDefault();
          e.stopPropagation();
          showToast("Window minimize is disabled while fullscreen is locked.");
          return;
        }
        if (e.metaKey && !e.shiftKey && !e.altKey && !e.ctrlKey && e.key.toLowerCase() === "h") {
          e.preventDefault();
          e.stopPropagation();
          showToast("Hiding VEXEL is disabled while fullscreen is locked.");
          return;
        }
      }

      if (primary && !e.shiftKey && !e.altKey && e.key === ",") {
        e.preventDefault();
        setSettingsOpen(true);
        return;
      }

      if (primary && e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
        return;
      }

      if (primary && e.key.toLowerCase() === "s") {
        e.preventDefault();
        flushSave().then(() => showToast("Code saved."));
        return;
      }

      if (primary && e.shiftKey && e.key === "Enter") {
        e.preventDefault();
        handleSubmit();
        return;
      }

      if (primary && !e.shiftKey && e.key === "Enter") {
        e.preventDefault();
        handleRun();
        return;
      }

      if (primary && e.key === "[") {
        e.preventDefault();
        if (quizState) handleSelectQuestion(quizState.currentQuestionIndex - 1);
        return;
      }

      if (primary && e.key === "]") {
        e.preventDefault();
        if (quizState) handleSelectQuestion(quizState.currentQuestionIndex + 1);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [
    flushSave,
    handleRun,
    handleSelectQuestion,
    handleSubmit,
    handleToggleFullscreen,
    quizState,
    settings.fullscreenLocked,
    showToast,
  ]);

  // Panel resize mouse listeners
  useEffect(() => {
    if (!dragging) return;
    const onMove = (e: MouseEvent) => {
      if (dragging === "sidebar") {
        setSidebarWidth(Math.max(190, Math.min(380, e.clientX)));
      } else if (dragging === "split" && workspaceRef.current) {
        const rect = workspaceRef.current.getBoundingClientRect();
        const available = rect.width - sidebarWidth;
        if (available > 300) {
          const raw = (e.clientX - rect.left - sidebarWidth) / available;
          setQuestionRatio(Math.max(0.24, Math.min(0.62, raw)));
        }
      } else if (dragging === "results" && editorColumnRef.current) {
        const rect = editorColumnRef.current.getBoundingClientRect();
        const nextH = rect.bottom - e.clientY;
        setResultsHeight(Math.max(120, Math.min(rect.height - 160, nextH)));
      }
    };
    const onUp = () => setDragging(null);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    document.body.style.cursor = dragging === "results" ? "row-resize" : "col-resize";
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      document.body.style.cursor = "";
    };
  }, [dragging, sidebarWidth]);

  // Derived timers (pauses automatically when app is closed or quiz hasn't started)
  const elapsedMs =
    quizState?.hasPack && quizState.quizStarted
      ? timerAnchorRef.current.baseElapsedMs +
        Math.max(0, nowMs - timerAnchorRef.current.fetchedAtLocalMs)
      : 0;
  const bonusLimitMs = quizState ? Math.round(quizState.bonusTimeMinutes * 60_000) : 0;
  const bonusRemainingMs = Math.max(0, bonusLimitMs - elapsedMs);
  const bonusExpired = Boolean(
    quizState?.hasPack && quizState.quizStarted && elapsedMs >= bonusLimitMs
  );
  const systemClock = formatClock(new Date());

  const currentQuestion = quizState?.hasPack
    ? quizState.questions[quizState.currentQuestionIndex]
    : undefined;
  const currentScore = quizState?.hasPack
    ? quizState.questionScores[quizState.currentQuestionIndex]
    : undefined;

  const paletteActions: CommandPaletteAction[] = useMemo(() => {
    const list: CommandPaletteAction[] = [
      {
        id: "run",
        label: "Run Public Examples",
        category: "Execution",
        shortcut: `${modKey}+Enter`,
        disabled: !quizState?.hasPack,
        action: handleRun,
      },
      {
        id: "submit",
        label: "Submit Solution (Hidden Testcases)",
        category: "Execution",
        shortcut: `${modKey}+Shift+Enter`,
        disabled: !quizState?.hasPack,
        action: handleSubmit,
      },
      {
        id: "save",
        label: "Save Code Immediately",
        category: "Editor",
        shortcut: `${modKey}+S`,
        disabled: !quizState?.hasPack,
        action: () => {
          flushSave().then(() => showToast("Code saved."));
        },
      },
      {
        id: "lang-java",
        label: "Switch Language to Java",
        category: "Editor",
        disabled: !quizState?.hasPack,
        action: () => handleChangeLanguage("java"),
      },
      {
        id: "lang-python",
        label: "Switch Language to Python",
        category: "Editor",
        disabled: !quizState?.hasPack,
        action: () => handleChangeLanguage("python"),
      },
      {
        id: "reset-code",
        label: "Reset Current Code to Template",
        category: "Editor",
        disabled: !quizState?.hasPack,
        action: () => setResetConfirmOpen(true),
      },
      {
        id: "prev-q",
        label: "Previous Question",
        category: "Navigation",
        shortcut: `${modKey}+[`,
        disabled: !quizState?.hasPack || quizState.currentQuestionIndex <= 0,
        action: () => {
          if (quizState) handleSelectQuestion(quizState.currentQuestionIndex - 1);
        },
      },
      {
        id: "next-q",
        label: "Next Question",
        category: "Navigation",
        shortcut: `${modKey}+]`,
        disabled:
          !quizState?.hasPack ||
          quizState.currentQuestionIndex >= quizState.questions.length - 1,
        action: () => {
          if (quizState) handleSelectQuestion(quizState.currentQuestionIndex + 1);
        },
      },
      {
        id: "fullscreen",
        label: isFullscreen ? "Exit Fullscreen" : "Enter Fullscreen",
        category: "Window",
        shortcut: "F11",
        action: handleToggleFullscreen,
      },
      {
        id: "deps",
        label: "Manage Java & Python Runtimes",
        category: "System",
        action: () => {
          refreshDependencies();
          setDepsModalOpen(true);
        },
      },
      {
        id: "settings",
        label: "Open Protected Settings",
        category: "System",
        shortcut: `${modKey}+,`,
        action: () => setSettingsOpen(true),
      },
    ];
    return list;
  }, [
    flushSave,
    handleChangeLanguage,
    handleRun,
    handleSelectQuestion,
    handleSubmit,
    handleToggleFullscreen,
    isFullscreen,
    quizState,
    refreshDependencies,
    showToast,
  ]);

  // Startup Splash Screen
  if (booting) {
    return (
      <div className="h-full w-full flex flex-col items-center justify-center bg-background gap-3">
        <VexelLogo size={48} />
        <div className="text-[13px] font-semibold tracking-[0.18em] text-foreground-strong">
          VEXEL
        </div>
      </div>
    );
  }

  // Initial JSON Import Screen
  if (!quizState || !quizState.hasPack || !currentQuestion) {
    return (
      <>
        <ImportScreen
          errors={importErrors}
          isImporting={isImporting}
          dependencies={dependencies}
          onSelectFile={handleImportJson}
          onOpenDependencies={() => {
            refreshDependencies();
            setDepsModalOpen(true);
          }}
        />
        <Modal
          open={depsModalOpen}
          onClose={() => setDepsModalOpen(false)}
          title="Runtime & Dependency Setup"
          subtitle="Manage Java JDK and Python 3 installations"
          maxWidth="max-w-2xl"
        >
          <div className="p-5">
            <DependencyPanel
              report={dependencies}
              settings={settings}
              allowCustomPaths={false}
              onRefresh={refreshDependencies}
            />
          </div>
        </Modal>
      </>
    );
  }

  // Ready-to-Start Screen (shown after JSON import or Restart Quiz until Start Quiz is clicked)
  if (!quizState.quizStarted) {
    return (
      <div className="h-full w-full flex flex-col bg-background overflow-hidden">
        {isMac && isFullscreen && (
          <div className="h-9 w-full bg-surface shrink-0" aria-hidden="true" />
        )}
        <div className="flex-1 min-h-0">
          <ReadyToStartScreen
            quizState={quizState}
            isStarting={isStartingQuiz}
            onStart={handleStartQuiz}
            onChangeFile={handleImportJson}
          />
        </div>
        {toast && (
          <div className="fixed bottom-4 right-4 z-50 px-3.5 py-2 rounded-md bg-surface-elevated border border-border-strong shadow-md text-xs font-medium text-foreground-strong animate-fade-in">
            {toast}
          </div>
        )}
      </div>
    );
  }

  return (
    <div className="h-full w-full flex flex-col bg-background text-foreground overflow-hidden">
      {/* Keep top navbar cleanly below macOS's menu bar / notch when in fullscreen */}
      {isMac && isFullscreen && (
        <div className="h-9 w-full bg-surface shrink-0" aria-hidden="true" />
      )}
      <Navbar
        quizName={quizState.name}
        systemClock={systemClock}
        elapsedMs={elapsedMs}
        bonusRemainingMs={bonusRemainingMs}
        bonusExpired={bonusExpired}
        totalPoints={quizState.totalPoints}
        isFullscreen={isFullscreen}
        fullscreenLocked={settings.fullscreenLocked}
        onToggleFullscreen={handleToggleFullscreen}
        onOpenCommandPalette={() => setPaletteOpen(true)}
        onOpenSettings={() => setSettingsOpen(true)}
      />

      {/* 3-Panel Resizable Workspace */}
      <div ref={workspaceRef} className="flex-1 min-h-0 flex overflow-hidden">
        {/* Left Sidebar */}
        <div style={{ width: sidebarWidth }} className="shrink-0 h-full min-h-0">
          <QuestionSidebar
            questions={quizState.questions}
            scores={quizState.questionScores}
            currentIndex={quizState.currentQuestionIndex}
            onSelect={handleSelectQuestion}
            onPrev={() => handleSelectQuestion(quizState.currentQuestionIndex - 1)}
            onNext={() => handleSelectQuestion(quizState.currentQuestionIndex + 1)}
          />
        </div>

        <div
          className="resize-handle resize-handle-vertical"
          data-dragging={dragging === "sidebar"}
          onMouseDown={() => setDragging("sidebar")}
        />

        {/* Central Question Panel */}
        <div
          style={{ width: `${questionRatio * 100}%` }}
          className="h-full min-h-0 min-w-[260px] shrink-0"
        >
          <QuestionPanel
            question={currentQuestion}
            score={currentScore}
            language={quizState.selectedLanguage}
            bonusPointsPerQuestion={quizState.bonusPointsPerQuestion}
            methodName={settings.methodName}
          />
        </div>

        <div
          className="resize-handle resize-handle-vertical"
          data-dragging={dragging === "split"}
          onMouseDown={() => setDragging("split")}
        />

        {/* Right Editor + Results Column */}
        <div
          ref={editorColumnRef}
          className="flex-1 min-w-[320px] min-h-0 flex flex-col overflow-hidden"
        >
          <div className="flex-1 min-h-[160px] overflow-hidden">
            <CodeEditor
              question={currentQuestion}
              language={quizState.selectedLanguage}
              code={code}
              saveStatus={saveStatus}
              settings={settings}
              dependencies={dependencies}
              isRunning={isRunning}
              isSubmitting={isSubmitting}
              onChangeCode={handleCodeChange}
              onChangeLanguage={handleChangeLanguage}
              onSaveNow={() => {
                flushSave().then(() => showToast("Code saved."));
              }}
              onResetTemplate={() => setResetConfirmOpen(true)}
              onRun={handleRun}
              onSubmit={handleSubmit}
              onOpenDependencies={() => {
                refreshDependencies();
                setDepsModalOpen(true);
              }}
              onOpenSettings={() => setSettingsOpen(true)}
            />
          </div>

          <div
            className="resize-handle resize-handle-horizontal"
            data-dragging={dragging === "results"}
            onMouseDown={() => setDragging("results")}
          />

          <div style={{ height: resultsHeight }} className="shrink-0 min-h-[120px]">
            <ResultsPanel
              question={currentQuestion}
              activeTab={resultsTab}
              onTabChange={setResultsTab}
              runResult={runResultsMap[currentQuestion.index] ?? null}
              submitResult={submitResultsMap[currentQuestion.index] ?? null}
              history={historyMap[currentQuestion.index] ?? []}
              isRunning={isRunning}
              isSubmitting={isSubmitting}
              execError={execError}
            />
          </div>
        </div>
      </div>

      {/* Subtle Toast Notification */}
      {toast && (
        <div className="fixed bottom-4 right-4 z-50 px-3.5 py-2 rounded-md bg-surface-elevated border border-border-strong shadow-md text-xs font-medium text-foreground-strong animate-fade-in">
          {toast}
        </div>
      )}

      {/* Command Palette */}
      <CommandPalette
        open={paletteOpen}
        actions={paletteActions}
        onClose={() => setPaletteOpen(false)}
      />

      {/* Protected Settings Modal */}
      <SettingsModal
        open={settingsOpen}
        onClose={handleCloseSettings}
        unlocked={settingsUnlocked}
        onUnlockedChange={setSettingsUnlocked}
        quizState={quizState}
        settings={settings}
        dependencies={dependencies}
        elapsedMs={elapsedMs}
        bonusRemainingMs={bonusRemainingMs}
        bonusExpired={bonusExpired}
        onSettingsUpdated={(next) => {
          setSettings(next);
        }}
        onQuizStateUpdated={async (next) => {
          applyQuizState(next);
          if (next.hasPack) {
            await loadDraft(next, next.currentQuestionIndex, next.selectedLanguage, settings);
            refreshHistory(next.currentQuestionIndex);
          }
        }}
        onRefreshDependencies={refreshDependencies}
        onChangeJsonFile={handleImportJson}
      />

      {/* Dependency Setup Modal */}
      <Modal
        open={depsModalOpen}
        onClose={() => setDepsModalOpen(false)}
        title="Runtime & Dependency Setup"
        subtitle="Detect, install, or verify Java JDK and Python 3"
        maxWidth="max-w-2xl"
      >
        <div className="p-5">
          <DependencyPanel
            report={dependencies}
            settings={settings}
            allowCustomPaths={false}
            onRefresh={refreshDependencies}
          />
        </div>
      </Modal>

      {/* Reset Template Confirmation */}
      <ConfirmDialog
        open={resetConfirmOpen}
        title="Reset Code to Default Template?"
        description="Your current code for this question and language will be replaced with the starter template."
        confirmLabel="Reset Code"
        onConfirm={handleConfirmResetTemplate}
        onCancel={() => setResetConfirmOpen(false)}
      />
    </div>
  );
}
