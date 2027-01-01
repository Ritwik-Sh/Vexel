import React from "react";
import { AlertCircle, FolderOpen, Loader2 } from "lucide-react";
import { VexelLogo } from "./VexelLogo";
import type { DependencyReport, ValidationErrorItem } from "../../types";

interface ImportScreenProps {
  errors: ValidationErrorItem[];
  isImporting: boolean;
  dependencies: DependencyReport | null;
  onSelectFile: () => void;
  onOpenDependencies: () => void;
}

export const ImportScreen: React.FC<ImportScreenProps> = ({
  errors,
  isImporting,
  dependencies,
  onSelectFile,
  onOpenDependencies,
}) => {
  return (
    <div className="h-full w-full flex items-center justify-center bg-background px-8 py-10 overflow-y-auto">
      {/* Open-canvas asymmetric launcher — no glowing box or generic centered card */}
      <div className="w-full max-w-3xl grid grid-cols-1 md:grid-cols-[1.35fr_1fr] gap-12 md:gap-16 items-start animate-fade-in">
        {/* Left: Identity & Primary Action */}
        <div className="space-y-6">
          <div className="space-y-3">
            <VexelLogo size={40} showWordmark wordmarkClassName="text-[18px] tracking-[0.14em]" />
            <h1 className="text-[22px] font-semibold tracking-tight text-foreground-strong leading-snug">
              Open a question pack
            </h1>
            <p className="text-[13px] text-muted leading-relaxed max-w-sm">
              Select a JSON assessment file to load problems, examples, hidden
              testcases, and scoring rules.
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-3 pt-1">
            <button
              type="button"
              disabled={isImporting}
              onClick={onSelectFile}
              className="inline-flex items-center gap-2 px-4 py-2 rounded bg-primary hover:bg-primary-hover text-primary-foreground text-[13px] font-medium transition-colors disabled:opacity-55 disabled:cursor-not-allowed"
            >
              {isImporting ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <FolderOpen className="w-3.5 h-3.5" strokeWidth={1.75} />
              )}
              <span>{isImporting ? "Validating…" : "Select JSON File…"}</span>
            </button>
          </div>

          {errors.length > 0 && (
            <div className="pl-3.5 border-l-2 border-error space-y-2 pt-0.5">
              <div className="flex items-center gap-1.5 text-error text-[12px] font-medium">
                <AlertCircle className="w-3.5 h-3.5 shrink-0" />
                <span>
                  {errors.length} validation {errors.length === 1 ? "error" : "errors"}
                </span>
              </div>
              <ul className="space-y-1.5 max-h-44 overflow-y-auto pr-1">
                {errors.map((err, i) => (
                  <li key={i} className="text-[12px] text-foreground leading-snug">
                    <code className="font-mono text-[11px] text-error mr-2">
                      {err.path}
                    </code>
                    <span className="text-muted">{err.message}</span>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>

        {/* Right: Quiet Hairline-Divided Environment Spec List */}
        <div className="md:border-l md:border-border md:pl-10 space-y-3 pt-1">
          <div className="flex items-center justify-between">
            <span className="text-[12px] font-medium text-foreground-strong">
              Runtimes
            </span>
            <button
              type="button"
              onClick={onOpenDependencies}
              className="text-[11.5px] text-muted hover:text-foreground-strong transition-colors"
            >
              Configure
            </button>
          </div>

          <div className="divide-y divide-border text-[12.5px]">
            <div className="flex items-center justify-between py-2.5">
              <span className="text-muted">Java JDK</span>
              {dependencies ? (
                dependencies.javaReady ? (
                  <span className="font-mono text-[12px] text-success">
                    {dependencies.javaJdk.version ?? "Ready"}
                  </span>
                ) : (
                  <span className="text-[12px] text-warning">Missing</span>
                )
              ) : (
                <span className="text-[12px] text-muted-foreground">Checking…</span>
              )}
            </div>

            <div className="flex items-center justify-between py-2.5">
              <span className="text-muted">Python 3</span>
              {dependencies ? (
                dependencies.pythonReady ? (
                  <span className="font-mono text-[12px] text-success">
                    {dependencies.python.version ?? "Ready"}
                  </span>
                ) : (
                  <span className="text-[12px] text-warning">Missing</span>
                )
              ) : (
                <span className="text-[12px] text-muted-foreground">Checking…</span>
              )}
            </div>

            <div className="flex items-center justify-between py-2.5">
              <span className="text-muted">Execution</span>
              <span className="text-[12px] text-foreground">Local · Offline</span>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
