import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  ExternalLink,
  FolderCog,
  Loader2,
  RefreshCw,
  ShieldCheck,
  XCircle,
} from "lucide-react";
import { api } from "../../services/api";
import type {
  AppSettings,
  DependencyInfo,
  DependencyReport,
  DownloadProgressPayload,
  DownloadResult,
  InstallerPlan,
} from "../../types";
import { formatBytes } from "../../utils/formatters";
import { ConfirmDialog, Modal } from "../Common/Modal";

interface DependencyPanelProps {
  report: DependencyReport | null;
  settings: AppSettings;
  allowCustomPaths: boolean;
  onRefresh: () => Promise<void>;
  onSaveCustomPaths?: (paths: {
    customJavaPath: string;
    customJavacPath: string;
    customPythonPath: string;
  }) => Promise<void>;
}

export const DependencyPanel: React.FC<DependencyPanelProps> = ({
  report,
  settings,
  allowCustomPaths,
  onRefresh,
  onSaveCustomPaths,
}) => {
  const [checking, setChecking] = useState(false);
  const [javaPath, setJavaPath] = useState(settings.customJavaPath);
  const [javacPath, setJavacPath] = useState(settings.customJavacPath);
  const [pythonPath, setPythonPath] = useState(settings.customPythonPath);
  const [savingPaths, setSavingPaths] = useState(false);

  const [activePlan, setActivePlan] = useState<InstallerPlan | null>(null);
  const [loadingPlan, setLoadingPlan] = useState<"java" | "python" | null>(null);
  const [downloading, setDownloading] = useState(false);
  const [progress, setProgress] = useState<DownloadProgressPayload | null>(null);
  const [downloadResult, setDownloadResult] = useState<DownloadResult | null>(null);
  const [pendingLaunch, setPendingLaunch] = useState<DownloadResult | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [showInstructions, setShowInstructions] = useState<string | null>(null);

  useEffect(() => {
    setJavaPath(settings.customJavaPath);
    setJavacPath(settings.customJavacPath);
    setPythonPath(settings.customPythonPath);
  }, [settings.customJavaPath, settings.customJavacPath, settings.customPythonPath]);

  useEffect(() => {
    const unlistenPromise = listen<DownloadProgressPayload>(
      "dependency-download-progress",
      (event) => {
        setProgress(event.payload);
      }
    );
    return () => {
      unlistenPromise.then((fn) => fn());
    };
  }, []);

  const handleRecheck = async () => {
    setChecking(true);
    setStatusError(null);
    try {
      await onRefresh();
    } finally {
      setChecking(false);
    }
  };

  const handlePrepareInstall = async (dep: "java" | "python") => {
    setLoadingPlan(dep);
    setStatusError(null);
    setDownloadResult(null);
    setProgress(null);
    try {
      const plan = await api.getInstallerPlan(dep);
      setActivePlan(plan);
    } catch (e) {
      setStatusError(String(e));
    } finally {
      setLoadingPlan(null);
    }
  };

  const handleDownload = async () => {
    if (!activePlan) return;
    setDownloading(true);
    setStatusError(null);
    try {
      const res = await api.downloadDependencyInstaller(activePlan);
      setDownloadResult(res);
      setPendingLaunch(res);
    } catch (e) {
      setStatusError(String(e));
    } finally {
      setDownloading(false);
    }
  };

  const handleConfirmLaunch = async () => {
    if (!pendingLaunch) return;
    try {
      await api.launchDependencyInstaller(pendingLaunch.filePath);
      setPendingLaunch(null);
    } catch (e) {
      setStatusError(String(e));
      setPendingLaunch(null);
    }
  };

  const handleOpenOfficial = async (url: string) => {
    try {
      await openUrl(url);
    } catch (e) {
      setStatusError(`Could not open browser: ${String(e)}`);
    }
  };

  const handleSavePaths = async () => {
    if (!onSaveCustomPaths) return;
    setSavingPaths(true);
    setStatusError(null);
    try {
      await onSaveCustomPaths({
        customJavaPath: javaPath.trim(),
        customJavacPath: javacPath.trim(),
        customPythonPath: pythonPath.trim(),
      });
      await onRefresh();
    } catch (e) {
      setStatusError(String(e));
    } finally {
      setSavingPaths(false);
    }
  };

  const rows: DependencyInfo[] = report
    ? [report.javaJre, report.javaJdk, report.python]
    : [];

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="text-xs text-muted">
          Detected OS:{" "}
          <span className="font-mono text-foreground-strong">
            {report ? `${report.os} (${report.arch})` : "Detecting…"}
          </span>
        </div>
        <button
          type="button"
          onClick={handleRecheck}
          disabled={checking}
          className="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium rounded border border-border-strong bg-surface-elevated hover:bg-surface-hover text-foreground transition-colors disabled:opacity-50"
        >
          <RefreshCw className={`w-3.5 h-3.5 ${checking ? "animate-spin" : ""}`} />
          <span>Check Again</span>
        </button>
      </div>

      {statusError && (
        <div className="p-3 rounded-md border border-error bg-error-soft text-xs text-error flex items-start gap-2">
          <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
          <span>{statusError}</span>
        </div>
      )}

      {/* Status Table */}
      <div className="rounded-md border border-border overflow-hidden">
        <table className="w-full text-xs border-collapse">
          <thead>
            <tr className="bg-surface-elevated border-b border-border text-[11px] uppercase tracking-wider text-muted text-left">
              <th className="px-3.5 py-2 font-semibold">Dependency</th>
              <th className="px-3.5 py-2 font-semibold">Status</th>
              <th className="px-3.5 py-2 font-semibold">Version</th>
              <th className="px-3.5 py-2 font-semibold">Required</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-border bg-surface">
            {rows.map((dep) => (
              <tr key={dep.id}>
                <td className="px-3.5 py-2.5">
                  <div className="font-medium text-foreground-strong">{dep.name}</div>
                  {dep.path && (
                    <div
                      className="text-[11px] font-mono text-muted truncate max-w-[260px]"
                      title={dep.path}
                    >
                      {dep.path}
                    </div>
                  )}
                </td>
                <td className="px-3.5 py-2.5">
                  {dep.installed && dep.compatible ? (
                    <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-success-soft text-success font-semibold text-[11px]">
                      <CheckCircle2 className="w-3 h-3" />
                      Installed
                    </span>
                  ) : dep.installed ? (
                    <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-warning-soft text-warning font-semibold text-[11px]">
                      <AlertTriangle className="w-3 h-3" />
                      Outdated
                    </span>
                  ) : (
                    <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-error-soft text-error font-semibold text-[11px]">
                      <XCircle className="w-3 h-3" />
                      Missing
                    </span>
                  )}
                </td>
                <td className="px-3.5 py-2.5 font-mono text-foreground">
                  {dep.version ?? "—"}
                </td>
                <td className="px-3.5 py-2.5 text-muted">{dep.requiredVersion}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      {/* Action Cards for Java and Python */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
        <div className="p-3.5 rounded-md border border-border bg-surface-elevated space-y-2.5">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-foreground-strong">
              Java (OpenJDK 21 LTS)
            </span>
            <span
              className={`text-[11px] font-semibold ${
                report?.javaReady ? "text-success" : "text-warning"
              }`}
            >
              {report?.javaReady ? "Ready" : "Action Needed"}
            </span>
          </div>
          <p className="text-[11.5px] text-muted leading-snug">
            Required to compile and run Java solutions. Uses Eclipse Temurin OpenJDK.
          </p>
          <div className="flex items-center gap-2 pt-1">
            <button
              type="button"
              disabled={loadingPlan === "java"}
              onClick={() => handlePrepareInstall("java")}
              className="flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded text-xs font-semibold bg-primary hover:bg-primary-hover text-primary-foreground transition-colors disabled:opacity-60"
            >
              {loadingPlan === "java" ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Download className="w-3.5 h-3.5" />
              )}
              <span>{report?.javaReady ? "Update Java" : "Install Java"}</span>
            </button>
            <button
              type="button"
              onClick={() =>
                handleOpenOfficial("https://adoptium.net/temurin/releases/?version=21")
              }
              title="Open Official Adoptium Download Page"
              className="p-1.5 rounded border border-border-strong bg-surface hover:bg-surface-hover text-muted hover:text-foreground transition-colors"
            >
              <ExternalLink className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <div className="p-3.5 rounded-md border border-border bg-surface-elevated space-y-2.5">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-foreground-strong">
              Python 3 (3.12+)
            </span>
            <span
              className={`text-[11px] font-semibold ${
                report?.pythonReady ? "text-success" : "text-warning"
              }`}
            >
              {report?.pythonReady ? "Ready" : "Action Needed"}
            </span>
          </div>
          <p className="text-[11.5px] text-muted leading-snug">
            Required to run Python solutions. Uses the official Python.org installer.
          </p>
          <div className="flex items-center gap-2 pt-1">
            <button
              type="button"
              disabled={loadingPlan === "python"}
              onClick={() => handlePrepareInstall("python")}
              className="flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded text-xs font-semibold bg-primary hover:bg-primary-hover text-primary-foreground transition-colors disabled:opacity-60"
            >
              {loadingPlan === "python" ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Download className="w-3.5 h-3.5" />
              )}
              <span>{report?.pythonReady ? "Update Python" : "Install Python"}</span>
            </button>
            <button
              type="button"
              onClick={() => handleOpenOfficial("https://www.python.org/downloads/")}
              title="Open Official Python Download Page"
              className="p-1.5 rounded border border-border-strong bg-surface hover:bg-surface-hover text-muted hover:text-foreground transition-colors"
            >
              <ExternalLink className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      </div>

      {/* Installer Plan Details & Consent Flow */}
      {activePlan && (
        <div className="p-4 rounded-md border border-primary bg-primary-soft space-y-3">
          <div className="flex items-start justify-between gap-2">
            <div>
              <h4 className="text-xs font-semibold text-foreground-strong">
                {activePlan.displayName} {activePlan.version}
              </h4>
              <p className="text-[11.5px] text-muted mt-0.5">
                {activePlan.filename || "Manual installation recommended"}
                {activePlan.sizeBytes ? ` • ${formatBytes(activePlan.sizeBytes)}` : ""}
              </p>
            </div>
            <button
              type="button"
              onClick={() => setActivePlan(null)}
              className="text-[11px] text-muted hover:text-foreground"
            >
              Dismiss
            </button>
          </div>

          <p className="text-[11.5px] text-foreground leading-relaxed bg-surface border border-border rounded p-2.5">
            {activePlan.manualInstructions}
          </p>

          {activePlan.sha256 && (
            <div className="text-[11px] text-muted flex items-center gap-1.5">
              <ShieldCheck className="w-3.5 h-3.5 text-success shrink-0" />
              <span className="truncate font-mono">
                SHA-256 verified against Adoptium metadata
              </span>
            </div>
          )}

          {progress && downloading && (
            <div className="space-y-1.5">
              <div className="flex items-center justify-between text-[11px] text-foreground">
                <span>{progress.message}</span>
                {progress.percent !== null && (
                  <span className="font-mono">{Math.round(progress.percent)}%</span>
                )}
              </div>
              <div className="w-full h-1.5 rounded-full bg-surface overflow-hidden">
                <div
                  className="h-full bg-primary transition-all duration-150"
                  style={{ width: `${progress.percent ?? 15}%` }}
                />
              </div>
            </div>
          )}

          {downloadResult && !downloading && (
            <div className="p-2.5 rounded bg-success-soft border border-success text-[11.5px] text-success flex items-center justify-between gap-2">
              <span>
                Downloaded{downloadResult.verifiedSha256 ? " & SHA-256 verified" : ""}!
              </span>
              <button
                type="button"
                onClick={() => setPendingLaunch(downloadResult)}
                className="px-2.5 py-1 rounded bg-success text-background font-semibold hover:opacity-90"
              >
                Launch Installer
              </button>
            </div>
          )}

          <div className="flex flex-wrap items-center gap-2 pt-1">
            {activePlan.canAutoDownload && (
              <button
                type="button"
                disabled={downloading}
                onClick={handleDownload}
                className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded text-xs font-semibold bg-primary hover:bg-primary-hover text-primary-foreground transition-colors disabled:opacity-60"
              >
                {downloading ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <Download className="w-3.5 h-3.5" />
                )}
                <span>{downloading ? "Downloading…" : "Download Official Installer"}</span>
              </button>
            )}
            <button
              type="button"
              onClick={() => handleOpenOfficial(activePlan.officialPageUrl)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded text-xs font-medium border border-border-strong bg-surface hover:bg-surface-hover text-foreground transition-colors"
            >
              <ExternalLink className="w-3.5 h-3.5" />
              <span>Open Official Download Page</span>
            </button>
          </div>
        </div>
      )}

      {/* Custom Executable Paths (editable inside authenticated Settings) */}
      {allowCustomPaths && onSaveCustomPaths && (
        <div className="pt-3 border-t border-border space-y-3">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground-strong">
            <FolderCog className="w-3.5 h-3.5 text-primary" />
            <span>Custom Executable Paths (Optional)</span>
          </div>
          <p className="text-[11px] text-muted">
            Leave blank for automatic detection. Specify full executable paths if using a
            non-standard runtime installation.
          </p>
          <div className="space-y-2.5 text-xs">
            <label className="block space-y-1">
              <span className="text-muted">Java Runtime (`java`)</span>
              <input
                type="text"
                value={javaPath}
                onChange={(e) => setJavaPath(e.target.value)}
                placeholder="Auto-detect"
                className="w-full px-3 py-1.5 rounded bg-background border border-border text-foreground font-mono text-[11.5px] focus:border-primary outline-none"
              />
            </label>
            <label className="block space-y-1">
              <span className="text-muted">Java Compiler (`javac`)</span>
              <input
                type="text"
                value={javacPath}
                onChange={(e) => setJavacPath(e.target.value)}
                placeholder="Auto-detect"
                className="w-full px-3 py-1.5 rounded bg-background border border-border text-foreground font-mono text-[11.5px] focus:border-primary outline-none"
              />
            </label>
            <label className="block space-y-1">
              <span className="text-muted">Python 3 (`python3` / `python.exe`)</span>
              <input
                type="text"
                value={pythonPath}
                onChange={(e) => setPythonPath(e.target.value)}
                placeholder="Auto-detect"
                className="w-full px-3 py-1.5 rounded bg-background border border-border text-foreground font-mono text-[11.5px] focus:border-primary outline-none"
              />
            </label>
            <div className="flex justify-end">
              <button
                type="button"
                disabled={savingPaths}
                onClick={handleSavePaths}
                className="px-3.5 py-1.5 rounded text-xs font-semibold bg-surface-elevated hover:bg-surface-hover border border-border-strong text-foreground transition-colors disabled:opacity-50"
              >
                {savingPaths ? "Saving & Detecting…" : "Save Paths & Detect"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* User Consent Confirmation before executing downloaded installer */}
      <ConfirmDialog
        open={pendingLaunch !== null}
        danger={false}
        title="Launch Official Installer?"
        description={
          pendingLaunch
            ? `VEXEL downloaded the installer to:\n${pendingLaunch.filePath}\n\n${
                pendingLaunch.verifiedSha256
                  ? "SHA-256 checksum verified successfully."
                  : "Please confirm you trust this official installer before launching it."
              } Click 'Check Again' after installation completes.`
            : ""
        }
        confirmLabel="Launch Installer"
        onConfirm={handleConfirmLaunch}
        onCancel={() => setPendingLaunch(null)}
      />

      {showInstructions && (
        <Modal
          open
          title="Manual Installation Instructions"
          onClose={() => setShowInstructions(null)}
        >
          <div className="p-5 text-xs text-foreground">{showInstructions}</div>
        </Modal>
      )}
    </div>
  );
};
