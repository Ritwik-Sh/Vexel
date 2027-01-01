import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertCircle,
  Code,
  Cpu,
  Download,
  ExternalLink,
  FileJson,
  FileText,
  Info,
  KeyRound,
  Loader2,
  LogOut,
  Check,
  Maximize2,
  Plus,
  Minus,
  RefreshCw,
  RotateCcw,
  Timer,
  Trash2,
  Trophy,
} from "lucide-react";
import { THEME_OPTIONS, normalizeThemeId } from "../../styles/themes";
import { api } from "../../services/api";
import type {
  AppSettings,
  DependencyReport,
  ManualAdjustment,
  QuizState,
  UpdateCheckResult,
  UpdateDownloadResult,
  UpdateProgressPayload,
} from "../../types";
import { formatBytes, formatHMS, formatPoints, formatTimestamp } from "../../utils/formatters";
import { ConfirmDialog, Modal } from "../Common/Modal";
import { VexelLogo } from "../Common/VexelLogo";
import { DependencyPanel } from "../DependencyManager/DependencyPanel";

type SettingsTab =
  | "quiz"
  | "timer"
  | "points"
  | "editor"
  | "window"
  | "runtime"
  | "app";

interface SettingsModalProps {
  open: boolean;
  onClose: () => void;
  unlocked: boolean;
  onUnlockedChange: (val: boolean) => void;
  quizState: QuizState;
  settings: AppSettings;
  dependencies: DependencyReport | null;
  elapsedMs: number;
  bonusRemainingMs: number;
  bonusExpired: boolean;
  onSettingsUpdated: (next: AppSettings) => void;
  onQuizStateUpdated: (next: QuizState) => void;
  onRefreshDependencies: () => Promise<void>;
  onChangeJsonFile: () => Promise<void>;
}

export const SettingsModal: React.FC<SettingsModalProps> = ({
  open,
  onClose,
  unlocked,
  onUnlockedChange,
  quizState,
  settings,
  dependencies,
  elapsedMs,
  bonusRemainingMs,
  bonusExpired,
  onSettingsUpdated,
  onQuizStateUpdated,
  onRefreshDependencies,
  onChangeJsonFile,
}) => {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [authError, setAuthError] = useState<string | null>(null);
  const [authenticating, setAuthenticating] = useState(false);

  const [tab, setTab] = useState<SettingsTab>("quiz");
  const [adjustments, setAdjustments] = useState<ManualAdjustment[]>([]);
  const [packLogPath, setPackLogPath] = useState<string | null>(null);
  const [adjAmount, setAdjAmount] = useState("5");
  const [adjReason, setAdjReason] = useState("");
  const [feedback, setFeedback] = useState<{ kind: "ok" | "err"; msg: string } | null>(null);

  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [downloadingUpdate, setDownloadingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressPayload | null>(null);
  const [downloadedUpdate, setDownloadedUpdate] = useState<UpdateDownloadResult | null>(null);
  const [pendingUpdateLaunch, setPendingUpdateLaunch] = useState<UpdateDownloadResult | null>(null);

  useEffect(() => {
    const unlistenPromise = listen<UpdateProgressPayload>(
      "update-download-progress",
      (event) => setUpdateProgress(event.payload)
    );
    return () => {
      unlistenPromise.then((fn) => fn());
    };
  }, []);

  const [confirmState, setConfirmState] = useState<{
    title: string;
    description: string;
    action: () => Promise<void>;
  } | null>(null);

  useEffect(() => {
    if (open && unlocked && tab === "points") {
      api.getManualAdjustments().then(setAdjustments).catch(() => {});
    }
    if (open && unlocked && tab === "quiz" && quizState.hasPack) {
      api.getPackLogPath().then(setPackLogPath).catch(() => setPackLogPath(null));
    }
  }, [open, unlocked, tab, quizState.hasPack]);

  useEffect(() => {
    if (open && !unlocked) {
      setAuthError(null);
      setPassword("");
    }
  }, [open, unlocked]);

  const showMsg = (kind: "ok" | "err", msg: string) => {
    setFeedback({ kind, msg });
    window.setTimeout(() => setFeedback(null), 3500);
  };

  const handleLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setAuthenticating(true);
    setAuthError(null);
    try {
      const ok = await api.unlockSettings(username, password);
      if (ok) {
        onUnlockedChange(true);
        setPassword("");
      } else {
        setAuthError("Invalid username or password.");
      }
    } catch (err) {
      setAuthError(String(err));
    } finally {
      setAuthenticating(false);
    }
  };

  const handleLock = async () => {
    await api.lockSettings();
    onUnlockedChange(false);
  };

  const updateSetting = async <K extends keyof AppSettings>(
    key: K,
    value: AppSettings[K]
  ) => {
    try {
      const updated = await api.updateAppSettings({ ...settings, [key]: value });
      onSettingsUpdated(updated);
    } catch (err) {
      showMsg("err", String(err));
    }
  };

  const maybeConfirm = (title: string, description: string, action: () => Promise<void>) => {
    if (!settings.confirmBeforeReset) {
      action();
      return;
    }
    setConfirmState({ title, description, action });
  };

  const handleAdjustment = async (sign: 1 | -1) => {
    const num = Number(adjAmount);
    if (!Number.isFinite(num) || num <= 0) {
      showMsg("err", "Enter a positive numeric point value.");
      return;
    }
    if (!adjReason.trim()) {
      showMsg("err", "Please enter a short description for this adjustment.");
      return;
    }
    try {
      const next = await api.addManualPointsAdjustment(sign * num, adjReason.trim());
      onQuizStateUpdated(next);
      setAdjReason("");
      const list = await api.getManualAdjustments();
      setAdjustments(list);
      showMsg("ok", `${sign > 0 ? "Added" : "Subtracted"} ${num} point(s).`);
    } catch (err) {
      showMsg("err", String(err));
    }
  };

  if (!open) return null;

  // AUTHENTICATION GATE
  if (!unlocked) {
    return (
      <Modal
        open={open}
        onClose={onClose}
        maxWidth="max-w-sm"
      >
        <form onSubmit={handleLogin} className="p-6 space-y-5">
          <div className="flex items-center gap-3">
            <VexelLogo size={36} />
            <div>
              <h2 className="text-[14px] font-semibold text-foreground-strong tracking-tight">
                Settings
              </h2>
              <p className="text-[12px] text-muted">Enter credentials to unlock.</p>
            </div>
          </div>

          {authError && (
            <div className="pl-3 border-l-2 border-error py-1 text-[12px] text-error flex items-center gap-2">
              <AlertCircle className="w-3.5 h-3.5 shrink-0" />
              <span>{authError}</span>
            </div>
          )}

          <div className="space-y-3">
            <label className="block space-y-1 text-xs">
              <span className="text-muted font-medium">Username</span>
              <input
                type="text"
                autoFocus
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                className="w-full px-3 py-2 rounded bg-background border border-border text-foreground-strong focus:border-primary outline-none"
                placeholder="Enter username"
              />
            </label>
            <label className="block space-y-1 text-xs">
              <span className="text-muted font-medium">Password</span>
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                className="w-full px-3 py-2 rounded bg-background border border-border text-foreground-strong focus:border-primary outline-none"
                placeholder="Enter password"
              />
            </label>
          </div>

          <div className="flex items-center gap-2 pt-2">
            <button
              type="button"
              onClick={onClose}
              className="flex-1 py-2 rounded text-xs font-medium border border-border-strong bg-surface-elevated hover:bg-surface-hover text-foreground transition-colors"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={authenticating || !username || !password}
              className="flex-1 inline-flex items-center justify-center gap-1.5 py-2 rounded text-xs font-semibold bg-primary hover:bg-primary-hover text-primary-foreground transition-colors disabled:opacity-50"
            >
              <KeyRound className="w-3.5 h-3.5" />
              <span>{authenticating ? "Verifying…" : "Unlock"}</span>
            </button>
          </div>
        </form>
      </Modal>
    );
  }

  const navItems: { id: SettingsTab; label: string; icon: React.ReactNode }[] = [
    { id: "quiz", label: "Quiz Management", icon: <FileJson className="w-4 h-4" /> },
    { id: "timer", label: "Timer", icon: <Timer className="w-4 h-4" /> },
    { id: "points", label: "Points", icon: <Trophy className="w-4 h-4" /> },
    { id: "editor", label: "Editor", icon: <Code className="w-4 h-4" /> },
    { id: "window", label: "Window", icon: <Maximize2 className="w-4 h-4" /> },
    { id: "runtime", label: "Runtimes", icon: <Cpu className="w-4 h-4" /> },
    { id: "app", label: "Application", icon: <Info className="w-4 h-4" /> },
  ];

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Settings"
      maxWidth="max-w-4xl"
    >
      <div className="flex min-h-[500px] h-[68vh]">
        {/* Left Navigation */}
        <aside className="w-48 shrink-0 border-r border-border bg-surface-elevated p-2 flex flex-col justify-between">
          <div className="space-y-0.5">
            {navItems.map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => setTab(item.id)}
                className={`w-full flex items-center gap-2.5 px-3 py-2 rounded text-xs font-medium transition-colors ${
                  tab === item.id
                    ? "bg-primary-soft text-primary"
                    : "text-muted hover:text-foreground hover:bg-surface-hover"
                }`}
              >
                {item.icon}
                <span>{item.label}</span>
              </button>
            ))}
          </div>

          <button
            type="button"
            onClick={handleLock}
            className="flex items-center gap-2 px-3 py-2 rounded text-xs font-medium text-error hover:bg-error-soft transition-colors"
          >
            <LogOut className="w-3.5 h-3.5" />
            <span>Lock Settings</span>
          </button>
        </aside>

        {/* Right Content */}
        <div className="flex-1 overflow-y-auto p-5 space-y-5">
          {feedback && (
            <div
              className={`px-3 py-2 rounded text-xs font-medium border ${
                feedback.kind === "ok"
                  ? "bg-success-soft border-success text-success"
                  : "bg-error-soft border-error text-error"
              }`}
            >
              {feedback.msg}
            </div>
          )}

          {/* QUIZ MANAGEMENT */}
          {tab === "quiz" && (
            <div className="space-y-4">
              <h3 className="text-sm font-semibold text-foreground-strong">
                Quiz Management
              </h3>
              <div className="p-3.5 rounded-md border border-border bg-surface-elevated text-xs space-y-1">
                <div className="text-muted">Active Question Pack</div>
                <div className="font-semibold text-foreground-strong">
                  {quizState.hasPack ? quizState.name : "None loaded"}
                </div>
                {quizState.sourcePath && (
                  <div className="font-mono text-[11px] text-muted break-all pt-1">
                    {quizState.sourcePath}
                  </div>
                )}
              </div>

              {quizState.hasPack && (
                <div className="p-3.5 rounded-md border border-border bg-surface-elevated text-xs flex items-start justify-between gap-3">
                  <div className="min-w-0 space-y-1">
                    <div className="flex items-center gap-1.5 text-foreground-strong font-semibold">
                      <FileText className="w-3.5 h-3.5 text-primary shrink-0" />
                      <span>Plain-Text Submission Log</span>
                    </div>
                    <p className="text-[11px] text-muted">
                      Records every submission, score breakdown, manual adjustment, reset event, and why any testcase failed.
                    </p>
                    {packLogPath && (
                      <div className="font-mono text-[10.5px] text-muted break-all pt-0.5">
                        {packLogPath}
                      </div>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={async () => {
                      try {
                        const opened = await api.openPackLogFile();
                        setPackLogPath(opened);
                      } catch (e) {
                        showMsg("err", String(e));
                      }
                    }}
                    className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded text-xs font-medium border border-border-strong bg-surface hover:bg-surface-hover text-foreground shrink-0 transition-colors"
                  >
                    <ExternalLink className="w-3.5 h-3.5" />
                    <span>Open Log</span>
                  </button>
                </div>
              )}

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                <button
                  type="button"
                  onClick={onChangeJsonFile}
                  className="flex items-center justify-center gap-2 px-4 py-2.5 rounded text-xs font-semibold bg-primary hover:bg-primary-hover text-primary-foreground transition-colors"
                >
                  <FileJson className="w-4 h-4" />
                  <span>Change Questions JSON</span>
                </button>
                <button
                  type="button"
                  disabled={!quizState.hasPack}
                  onClick={async () => {
                    try {
                      const res = await api.reloadQuestionPack();
                      if (res.ok && res.state) {
                        onQuizStateUpdated(res.state);
                        showMsg("ok", "Question pack reloaded from disk.");
                      } else {
                        showMsg("err", res.errors[0]?.message ?? "Failed to reload.");
                      }
                    } catch (e) {
                      showMsg("err", String(e));
                    }
                  }}
                  className="flex items-center justify-center gap-2 px-4 py-2.5 rounded text-xs font-medium border border-border-strong bg-surface-elevated hover:bg-surface-hover text-foreground disabled:opacity-45 transition-colors"
                >
                  <RefreshCw className="w-4 h-4" />
                  <span>Reload Current Pack</span>
                </button>
              </div>

              <div className="pt-3 border-t border-border space-y-2.5">
                <div className="text-xs font-semibold text-error">Danger Zone</div>
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    disabled={!quizState.hasPack}
                    onClick={() =>
                      maybeConfirm(
                        "Restart Quiz?",
                        "This will reset all code drafts, scores, submission history, manual adjustments, and timers, then return to the Start Quiz screen.",
                        async () => {
                          const next = await api.resetEntireQuiz();
                          onQuizStateUpdated(next);
                          setAdjustments([]);
                          onClose();
                        }
                      )
                    }
                    className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded text-xs font-semibold border border-warning text-warning hover:bg-warning-soft disabled:opacity-45 transition-colors"
                  >
                    <RotateCcw className="w-3.5 h-3.5" />
                    <span>Restart Quiz</span>
                  </button>
                  <button
                    type="button"
                    disabled={!quizState.hasPack}
                    onClick={() =>
                      maybeConfirm(
                        "Reset All Question Progress?",
                        "This will erase all saved code drafts, question scores, and submission history. The quiz timer and manual point adjustments will remain.",
                        async () => {
                          const next = await api.resetAllProgress();
                          onQuizStateUpdated(next);
                          showMsg("ok", "All question progress reset.");
                        }
                      )
                    }
                    className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded text-xs font-medium border border-error text-error hover:bg-error-soft disabled:opacity-45 transition-colors"
                  >
                    <RotateCcw className="w-3.5 h-3.5" />
                    <span>Reset Question Progress</span>
                  </button>
                  <button
                    type="button"
                    disabled={!quizState.hasPack}
                    onClick={() =>
                      maybeConfirm(
                        "Reset Entire Quiz?",
                        "This will permanently erase all saved code, scores, submission history, manual adjustments, and reset the quiz timer to 00:00:00.",
                        async () => {
                          const next = await api.resetEntireQuiz();
                          onQuizStateUpdated(next);
                          setAdjustments([]);
                          onClose();
                        }
                      )
                    }
                    className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded text-xs font-semibold bg-error text-primary-foreground hover:opacity-90 disabled:opacity-45 transition-opacity"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    <span>Reset Entire Quiz</span>
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* TIMER */}
          {tab === "timer" && (
            <div className="space-y-4">
              <h3 className="text-sm font-semibold text-foreground-strong">
                Timer Management
              </h3>
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 text-xs">
                <div className="p-3.5 rounded-md border border-border bg-surface-elevated">
                  <div className="text-muted text-[11px] uppercase tracking-wider">
                    Elapsed Time
                  </div>
                  <div className="text-lg font-mono font-bold text-foreground-strong mt-1">
                    {formatHMS(elapsedMs)}
                  </div>
                </div>
                <div className="p-3.5 rounded-md border border-border bg-surface-elevated">
                  <div className="text-muted text-[11px] uppercase tracking-wider">
                    Bonus Countdown
                  </div>
                  <div
                    className={`text-lg font-mono font-bold mt-1 ${
                      bonusExpired ? "text-error" : "text-accent"
                    }`}
                  >
                    {bonusExpired ? "Expired" : formatHMS(bonusRemainingMs)}
                  </div>
                </div>
                <div className="p-3.5 rounded-md border border-border bg-surface-elevated">
                  <div className="text-muted text-[11px] uppercase tracking-wider">
                    Bonus Window
                  </div>
                  <div className="text-lg font-mono font-bold text-foreground-strong mt-1">
                    {quizState.bonusTimeMinutes} min
                  </div>
                </div>
              </div>
              <button
                type="button"
                onClick={() =>
                  maybeConfirm(
                    "Reset Quiz Timer?",
                    "This restarts elapsed time from 00:00:00 and re-opens the time-based bonus countdown.",
                    async () => {
                      const next = await api.resetQuizTimer();
                      onQuizStateUpdated(next);
                      showMsg("ok", "Quiz timer reset.");
                    }
                  )
                }
                className="inline-flex items-center gap-1.5 px-4 py-2 rounded text-xs font-semibold border border-border-strong bg-surface-elevated hover:bg-surface-hover text-foreground transition-colors"
              >
                <RotateCcw className="w-3.5 h-3.5" />
                <span>Reset Quiz Timer</span>
              </button>
            </div>
          )}

          {/* POINTS */}
          {tab === "points" && (
            <div className="space-y-4">
              <h3 className="text-sm font-semibold text-foreground-strong">
                Points Management
              </h3>
              <div className="grid grid-cols-3 gap-3 text-xs">
                <div className="p-3 rounded-md border border-border bg-surface-elevated">
                  <div className="text-muted text-[11px]">Question Points</div>
                  <div className="text-lg font-mono font-bold text-foreground-strong mt-0.5">
                    {formatPoints(quizState.totalQuestionPoints)}
                  </div>
                </div>
                <div className="p-3 rounded-md border border-border bg-surface-elevated">
                  <div className="text-muted text-[11px]">Manual Adjustments</div>
                  <div className="text-lg font-mono font-bold text-info mt-0.5">
                    {quizState.totalManualPoints >= 0 ? "+" : ""}
                    {formatPoints(quizState.totalManualPoints)}
                  </div>
                </div>
                <div className="p-3 rounded-md border border-primary bg-primary-soft">
                  <div className="text-primary text-[11px] font-semibold">Total Score</div>
                  <div className="text-lg font-mono font-bold text-foreground-strong mt-0.5">
                    {formatPoints(quizState.totalPoints)}
                  </div>
                </div>
              </div>

              <div className="p-4 rounded-md border border-border bg-surface-elevated space-y-3">
                <div className="text-xs font-semibold text-foreground-strong">
                  Add or Reduce Points Manually
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-[110px_1fr] gap-2.5 text-xs">
                  <input
                    type="number"
                    min="0.5"
                    step="0.5"
                    value={adjAmount}
                    onChange={(e) => setAdjAmount(e.target.value)}
                    placeholder="Points"
                    className="px-3 py-1.5 rounded bg-background border border-border text-foreground font-mono focus:border-primary outline-none"
                  />
                  <input
                    type="text"
                    value={adjReason}
                    onChange={(e) => setAdjReason(e.target.value)}
                    placeholder="Reason / description (required)"
                    className="px-3 py-1.5 rounded bg-background border border-border text-foreground focus:border-primary outline-none"
                  />
                </div>
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    disabled={!quizState.hasPack}
                    onClick={() => handleAdjustment(1)}
                    className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded text-xs font-semibold bg-success text-background hover:opacity-90 disabled:opacity-45"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    <span>Add Points</span>
                  </button>
                  <button
                    type="button"
                    disabled={!quizState.hasPack}
                    onClick={() => handleAdjustment(-1)}
                    className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded text-xs font-semibold bg-error text-primary-foreground hover:opacity-90 disabled:opacity-45"
                  >
                    <Minus className="w-3.5 h-3.5" />
                    <span>Reduce Points</span>
                  </button>
                  <button
                    type="button"
                    disabled={!quizState.hasPack}
                    onClick={() =>
                      maybeConfirm(
                        "Reset All Points?",
                        "This clears all question scores and manual point adjustments. Your saved code drafts remain intact.",
                        async () => {
                          const next = await api.resetPoints();
                          onQuizStateUpdated(next);
                          setAdjustments([]);
                          showMsg("ok", "All points reset.");
                        }
                      )
                    }
                    className="ml-auto inline-flex items-center gap-1.5 px-3 py-1.5 rounded text-xs font-medium border border-error text-error hover:bg-error-soft disabled:opacity-45"
                  >
                    <RotateCcw className="w-3.5 h-3.5" />
                    <span>Reset Points</span>
                  </button>
                </div>
              </div>

              <div>
                <div className="text-xs font-semibold text-muted uppercase tracking-wider mb-2">
                  Adjustment History
                </div>
                {adjustments.length === 0 ? (
                  <p className="text-xs text-muted">No manual adjustments recorded.</p>
                ) : (
                  <div className="rounded-md border border-border overflow-hidden">
                    <table className="w-full text-xs border-collapse">
                      <thead>
                        <tr className="bg-surface-elevated border-b border-border text-[11px] uppercase text-muted text-left">
                          <th className="px-3 py-2 font-semibold">Delta</th>
                          <th className="px-3 py-2 font-semibold">Description</th>
                          <th className="px-3 py-2 font-semibold">Timestamp</th>
                        </tr>
                      </thead>
                      <tbody className="divide-y divide-border">
                        {adjustments.map((a) => (
                          <tr key={a.id}>
                            <td
                              className={`px-3 py-2 font-mono font-semibold ${
                                a.delta >= 0 ? "text-success" : "text-error"
                              }`}
                            >
                              {a.delta >= 0 ? "+" : ""}
                              {formatPoints(a.delta)}
                            </td>
                            <td className="px-3 py-2 text-foreground">{a.reason}</td>
                            <td className="px-3 py-2 text-muted text-[11px]">
                              {formatTimestamp(a.createdAt)}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>
            </div>
          )}

          {/* EDITOR */}
          {tab === "editor" && (
            <div className="space-y-4">
              <h3 className="text-sm font-semibold text-foreground-strong">
                Editor Settings
              </h3>
              <div className="space-y-2.5">
                <ToggleRow
                  label="Enable Autocomplete & Snippets"
                  description="Shows keywords, standard library APIs, symbols, and VS Code-style snippets."
                  checked={settings.autocomplete}
                  onChange={(v) => updateSetting("autocomplete", v)}
                />
                <ToggleRow
                  label="Automatic Code Formatting on Paste"
                  description="Applies indentation cleanup when pasting code into the editor."
                  checked={settings.autoFormat}
                  onChange={(v) => updateSetting("autoFormat", v)}
                />
                <ToggleRow
                  label="Word Wrapping"
                  description="Wrap long lines inside the code editor viewport."
                  checked={settings.wordWrap}
                  onChange={(v) => updateSetting("wordWrap", v)}
                />
                <ToggleRow
                  label="Show Minimap"
                  description="Display a code overview minimap on the right edge of the editor."
                  checked={settings.minimap}
                  onChange={(v) => updateSetting("minimap", v)}
                />

                <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 pt-2">
                  <label className="block space-y-1 text-xs p-3 rounded border border-border bg-surface-elevated">
                    <span className="text-muted">Font Size ({settings.fontSize}px)</span>
                    <input
                      type="range"
                      min={11}
                      max={24}
                      value={settings.fontSize}
                      onChange={(e) => updateSetting("fontSize", Number(e.target.value))}
                      className="w-full accent-primary"
                    />
                  </label>
                  <label className="block space-y-1 text-xs p-3 rounded border border-border bg-surface-elevated">
                    <span className="text-muted">Tab Size</span>
                    <select
                      value={settings.tabSize}
                      onChange={(e) => updateSetting("tabSize", Number(e.target.value))}
                      className="w-full px-2 py-1 rounded bg-background border border-border text-foreground"
                    >
                      <option value={2}>2 spaces</option>
                      <option value={4}>4 spaces</option>
                      <option value={8}>8 spaces</option>
                    </select>
                  </label>
                  <label className="block space-y-1 text-xs p-3 rounded border border-border bg-surface-elevated">
                    <span className="text-muted">Method Name</span>
                    <input
                      type="text"
                      value={settings.methodName}
                      onChange={(e) => updateSetting("methodName", e.target.value)}
                      className="w-full px-2 py-1 rounded bg-background border border-border text-foreground font-mono"
                    />
                  </label>
                </div>
              </div>
            </div>
          )}

          {/* WINDOW */}
          {tab === "window" && (
            <div className="space-y-4">
              <h3 className="text-sm font-semibold text-foreground-strong">
                Window Settings
              </h3>
              <ToggleRow
                label="Lock Fullscreen Mode"
                description="Enters kiosk-style fullscreen (on macOS, hides titlebar, menu bar, Dock, and Exit Full Screen button; on Windows, locks fullscreen and disables minimize). Blocks F11, Ctrl+Cmd+F, and Cmd+M until unlocked here. OS-level emergency controls remain available."
                checked={settings.fullscreenLocked}
                onChange={(v) => updateSetting("fullscreenLocked", v)}
              />
              <ToggleRow
                label="Start Application in Fullscreen"
                description="Automatically enter fullscreen when VEXEL launches."
                checked={settings.startupFullscreen}
                onChange={(v) => updateSetting("startupFullscreen", v)}
              />
            </div>
          )}

          {/* RUNTIMES */}
          {tab === "runtime" && (
            <div className="space-y-4">
              <h3 className="text-sm font-semibold text-foreground-strong">
                Runtime &amp; Dependencies
              </h3>
              <DependencyPanel
                report={dependencies}
                settings={settings}
                allowCustomPaths
                onRefresh={onRefreshDependencies}
                onSaveCustomPaths={async (paths) => {
                  const updated = await api.updateAppSettings({ ...settings, ...paths });
                  onSettingsUpdated(updated);
                  showMsg("ok", "Custom runtime paths saved.");
                }}
              />
            </div>
          )}

          {/* APPLICATION */}
          {tab === "app" && (
            <div className="space-y-4">
              <h3 className="text-sm font-semibold text-foreground-strong">
                Application Settings
              </h3>

              <div className="space-y-3 pb-3 border-b border-border">
                <div>
                  <div className="text-[12.5px] font-medium text-foreground-strong">
                    Color Theme
                  </div>
                  <div className="text-[11.5px] text-muted">
                    Applied across the entire IDE and code editor.
                  </div>
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-1">
                  {THEME_OPTIONS.map((t) => {
                    const active = normalizeThemeId(settings.theme) === t.id;
                    return (
                      <button
                        key={t.id}
                        type="button"
                        onClick={() => updateSetting("theme", t.id)}
                        className={`flex items-center justify-between gap-3 px-3 py-2 rounded text-left transition-colors ${
                          active
                            ? "bg-surface-active text-foreground-strong"
                            : "hover:bg-surface-hover text-foreground"
                        }`}
                      >
                        <div className="flex items-center gap-2.5 min-w-0">
                          <div className="flex items-center gap-1 shrink-0" aria-hidden="true">
                            {t.swatches.map((hex, i) => (
                              <span
                                key={i}
                                className="w-2.5 h-2.5 rounded-full"
                                style={{ backgroundColor: hex }}
                              />
                            ))}
                          </div>
                          <span className="text-[12.5px] font-medium truncate">
                            {t.label}
                          </span>
                        </div>
                        <div className="flex items-center gap-2 shrink-0">
                          <span className="text-[10.5px] text-muted-foreground capitalize">
                            {t.kind}
                          </span>
                          {active && <Check className="w-3.5 h-3.5 text-primary" />}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </div>

              <ToggleRow
                label="Confirm Before Resetting Data"
                description="Show a confirmation dialog before destructive reset actions."
                checked={settings.confirmBeforeReset}
                onChange={(v) => updateSetting("confirmBeforeReset", v)}
              />

              <div className="p-3.5 rounded-md border border-border bg-surface-elevated flex items-center justify-between gap-3">
                <div>
                  <div className="text-xs font-semibold text-foreground-strong">
                    Temporary Execution Cache
                  </div>
                  <div className="text-[11px] text-muted">
                    Remove any leftover sandbox working directories.
                  </div>
                </div>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const count = await api.clearCachedExecFiles();
                      showMsg("ok", `Cleared ${count} cached item(s).`);
                    } catch (e) {
                      showMsg("err", String(e));
                    }
                  }}
                  className="px-3 py-1.5 rounded text-xs font-medium border border-border-strong bg-surface hover:bg-surface-hover text-foreground"
                >
                  Clear Cache
                </button>
              </div>

              {/* Updates (GitHub Releases) */}
              <div className="pt-3 border-t border-border space-y-3">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <div className="text-[12.5px] font-medium text-foreground-strong">
                      Updates
                    </div>
                    <div className="text-[11.5px] text-muted">
                      Checks github.com/Ritwik-Sh/Vexel for new releases.
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={checkingUpdate || downloadingUpdate}
                    onClick={async () => {
                      setCheckingUpdate(true);
                      setUpdateError(null);
                      setDownloadedUpdate(null);
                      setUpdateProgress(null);
                      try {
                        const res = await api.checkForAppUpdates();
                        setUpdateInfo(res);
                      } catch (e) {
                        setUpdateError(String(e));
                      } finally {
                        setCheckingUpdate(false);
                      }
                    }}
                    className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded text-xs font-medium bg-surface-elevated hover:bg-surface-hover text-foreground shrink-0 disabled:opacity-50 transition-colors"
                  >
                    {checkingUpdate ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin text-primary" />
                    ) : (
                      <RefreshCw className="w-3.5 h-3.5" />
                    )}
                    <span>{checkingUpdate ? "Checking…" : "Check for Updates"}</span>
                  </button>
                </div>

                {updateError && (
                  <div className="pl-3 border-l-2 border-error py-1 text-[11.5px] text-error">
                    {updateError}
                  </div>
                )}

                {updateInfo && (
                  <div
                    className={`pl-3 border-l-2 py-1 space-y-2 text-[12px] ${
                      updateInfo.updateAvailable ? "border-primary" : "border-border-strong"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span
                        className={`font-medium ${
                          updateInfo.updateAvailable ? "text-primary" : "text-foreground"
                        }`}
                      >
                        {updateInfo.message}
                      </span>
                      <button
                        type="button"
                        onClick={() => openUrl(updateInfo.releaseUrl).catch(() => {})}
                        className="inline-flex items-center gap-1 text-[11px] text-muted hover:text-foreground-strong shrink-0"
                      >
                        <span>Releases</span>
                        <ExternalLink className="w-3 h-3" />
                      </button>
                    </div>

                    {updateInfo.updateAvailable && updateInfo.releaseNotes && (
                      <pre className="text-[11px] font-sans text-muted whitespace-pre-wrap max-h-28 overflow-y-auto">
                        {updateInfo.releaseNotes}
                      </pre>
                    )}

                    {updateProgress && downloadingUpdate && (
                      <div className="space-y-1">
                        <div className="flex items-center justify-between text-[11px] text-muted">
                          <span>{updateProgress.message}</span>
                          {updateProgress.percent !== null && (
                            <span className="font-mono">{Math.round(updateProgress.percent)}%</span>
                          )}
                        </div>
                        <div className="w-full h-1 rounded-full bg-surface-elevated overflow-hidden">
                          <div
                            className="h-full bg-primary transition-all duration-150"
                            style={{ width: `${updateProgress.percent ?? 15}%` }}
                          />
                        </div>
                      </div>
                    )}

                    {updateInfo.updateAvailable &&
                      updateInfo.assetDownloadUrl &&
                      updateInfo.assetName && (
                        <div className="flex flex-wrap items-center gap-2 pt-0.5">
                          {downloadedUpdate && !downloadingUpdate ? (
                            <button
                              type="button"
                              onClick={() => setPendingUpdateLaunch(downloadedUpdate)}
                              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded text-xs font-medium bg-success text-background hover:opacity-90"
                            >
                              <span>Install Update</span>
                            </button>
                          ) : (
                            <button
                              type="button"
                              disabled={downloadingUpdate}
                              onClick={async () => {
                                setDownloadingUpdate(true);
                                setUpdateError(null);
                                try {
                                  const dl = await api.downloadAppUpdate({
                                    downloadUrl: updateInfo.assetDownloadUrl!,
                                    filename: updateInfo.assetName!,
                                    expectedSha256: updateInfo.assetSha256,
                                    sizeBytes: updateInfo.assetSizeBytes,
                                  });
                                  setDownloadedUpdate(dl);
                                  setPendingUpdateLaunch(dl);
                                } catch (e) {
                                  setUpdateError(String(e));
                                } finally {
                                  setDownloadingUpdate(false);
                                }
                              }}
                              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded text-xs font-medium bg-primary hover:bg-primary-hover text-primary-foreground disabled:opacity-50"
                            >
                              {downloadingUpdate ? (
                                <Loader2 className="w-3.5 h-3.5 animate-spin" />
                              ) : (
                                <Download className="w-3.5 h-3.5" />
                              )}
                              <span>
                                {downloadingUpdate
                                  ? "Downloading…"
                                  : `Download ${updateInfo.assetName}${
                                      updateInfo.assetSizeBytes
                                        ? ` (${formatBytes(updateInfo.assetSizeBytes)})`
                                        : ""
                                    }`}
                              </span>
                            </button>
                          )}
                        </div>
                      )}
                  </div>
                )}
              </div>

              {/* About VEXEL */}
              <div className="pt-4 border-t border-border flex items-center gap-3.5">
                <VexelLogo size={36} />
                <div>
                  <div className="text-[13px] font-semibold tracking-[0.12em] text-foreground-strong">
                    VEXEL
                  </div>
                  <div className="text-[11.5px] text-muted">
                    Version {updateInfo?.currentVersion ?? "1.0.0"}
                  </div>
                </div>
              </div>
            </div>
          )}
        </div>
      </div>

      <ConfirmDialog
        open={pendingUpdateLaunch !== null}
        danger={false}
        title="Launch Update Installer?"
        description={
          pendingUpdateLaunch
            ? `VEXEL downloaded the update to:\n${pendingUpdateLaunch.filePath}\n\n${
                pendingUpdateLaunch.verifiedSha256
                  ? "SHA-256 checksum verified."
                  : "Confirm to launch the official GitHub Release installer."
              }`
            : ""
        }
        confirmLabel="Launch Installer"
        onConfirm={async () => {
          const target = pendingUpdateLaunch;
          setPendingUpdateLaunch(null);
          if (!target) return;
          try {
            await api.launchAppUpdate(target.filePath);
          } catch (e) {
            setUpdateError(String(e));
          }
        }}
        onCancel={() => setPendingUpdateLaunch(null)}
      />

      <ConfirmDialog
        open={confirmState !== null}
        title={confirmState?.title ?? ""}
        description={confirmState?.description ?? ""}
        confirmLabel="Confirm Reset"
        onConfirm={async () => {
          const fn = confirmState?.action;
          setConfirmState(null);
          if (fn) await fn();
        }}
        onCancel={() => setConfirmState(null)}
      />
    </Modal>
  );
};

interface ToggleRowProps {
  label: string;
  description: string;
  checked: boolean;
  onChange: (value: boolean) => void;
}

const ToggleRow: React.FC<ToggleRowProps> = ({
  label,
  description,
  checked,
  onChange,
}) => (
  <button
    type="button"
    onClick={() => onChange(!checked)}
    className="w-full flex items-center justify-between gap-4 py-3 px-1 border-b border-border hover:bg-surface-hover/50 text-left transition-colors"
  >
    <div className="min-w-0">
      <div className="text-[12.5px] font-medium text-foreground-strong">{label}</div>
      <div className="text-[11.5px] text-muted mt-0.5 leading-snug">{description}</div>
    </div>
    <div
      className={`w-8 h-[18px] rounded-full p-0.5 shrink-0 transition-colors ${
        checked ? "bg-primary" : "bg-border-strong"
      }`}
    >
      <div
        className={`w-3.5 h-3.5 rounded-full bg-primary-foreground shadow-sm transition-transform ${
          checked ? "translate-x-3.5" : "translate-x-0"
        }`}
      />
    </div>
  </button>
);
