import React, { useState } from "react";
import {
  AlertCircle,
  Check,
  Loader2,
  X,
} from "lucide-react";
import type {
  PublicQuestion,
  RunExamplesResponse,
  SubmissionHistoryItem,
  SubmitSolutionResponse,
} from "../../types";
import { formatPoints, formatTimestamp, formatValue } from "../../utils/formatters";
import { DifficultyBadge } from "../Common/DifficultyBadge";

export type ResultsTab = "run" | "submit" | "history";

interface ResultsPanelProps {
  question: PublicQuestion;
  activeTab: ResultsTab;
  onTabChange: (tab: ResultsTab) => void;
  runResult: RunExamplesResponse | null;
  submitResult: SubmitSolutionResponse | null;
  history: SubmissionHistoryItem[];
  isRunning: boolean;
  isSubmitting: boolean;
  execError: string | null;
}

export const ResultsPanel: React.FC<ResultsPanelProps> = ({
  question,
  activeTab,
  onTabChange,
  runResult,
  submitResult,
  history,
  isRunning,
  isSubmitting,
  execError,
}) => {
  const [selectedExampleIdx, setSelectedExampleIdx] = useState(0);

  const activeExample =
    runResult && runResult.results.length > 0
      ? runResult.results[Math.min(selectedExampleIdx, runResult.results.length - 1)]
      : null;

  return (
    <div className="h-full flex flex-col bg-surface min-h-0">
      {/* Clean Tab Strip */}
      <div className="h-9 flex items-center justify-between px-3 border-b border-border shrink-0">
        <div className="flex items-center gap-1 h-full">
          <button
            type="button"
            onClick={() => onTabChange("run")}
            className={`h-full flex items-center gap-1.5 px-2.5 text-[12px] font-medium border-b-2 transition-colors ${
              activeTab === "run"
                ? "border-primary text-foreground-strong"
                : "border-transparent text-muted hover:text-foreground"
            }`}
          >
            <span>Test Results</span>
            {runResult && (
              <span
                className={`text-[11px] font-mono tabular-nums ${
                  runResult.compiled && runResult.allPassed ? "text-success" : "text-error"
                }`}
              >
                {runResult.results.filter((r) => r.passed).length}/{runResult.results.length}
              </span>
            )}
          </button>

          <button
            type="button"
            onClick={() => onTabChange("submit")}
            className={`h-full flex items-center gap-1.5 px-2.5 text-[12px] font-medium border-b-2 transition-colors ${
              activeTab === "submit"
                ? "border-primary text-foreground-strong"
                : "border-transparent text-muted hover:text-foreground"
            }`}
          >
            <span>Submission</span>
            {submitResult && (
              <span
                className={`text-[11px] font-mono tabular-nums ${
                  submitResult.status === "completed"
                    ? "text-success"
                    : submitResult.status === "partial"
                    ? "text-warning"
                    : "text-error"
                }`}
              >
                {submitResult.passedTestcases}/{submitResult.totalTestcases}
              </span>
            )}
          </button>

          <button
            type="button"
            onClick={() => onTabChange("history")}
            className={`h-full flex items-center gap-1.5 px-2.5 text-[12px] font-medium border-b-2 transition-colors ${
              activeTab === "history"
                ? "border-primary text-foreground-strong"
                : "border-transparent text-muted hover:text-foreground"
            }`}
          >
            <span>History</span>
          </button>
        </div>

        <div className="flex items-center gap-2 pr-1 shrink-0">
          {isRunning || isSubmitting ? (
            <div className="flex items-center gap-1.5 text-[11.5px] text-muted">
              <Loader2 className="w-3 h-3 animate-spin text-primary" />
              <span>{isSubmitting ? "Grading…" : "Running…"}</span>
            </div>
          ) : (
            <div className="hidden sm:flex items-center gap-2 text-[11px] text-muted-foreground">
              <span className="font-mono tabular-nums">#{question.index + 1}</span>
              <DifficultyBadge difficulty={question.difficulty} compact />
            </div>
          )}
        </div>
      </div>

      {/* Body */}
      <div className="flex-1 min-h-0 overflow-y-auto px-4 py-3.5 select-text">
        {execError && (
          <div className="mb-3 pl-3 border-l-2 border-error py-1 text-xs text-error flex items-start gap-2">
            <AlertCircle className="w-3.5 h-3.5 shrink-0 mt-0.5" />
            <div className="whitespace-pre-wrap font-mono">{execError}</div>
          </div>
        )}

        {/* Loading State */}
        {(isRunning || isSubmitting) && (
          <div className="h-full min-h-[100px] flex items-center justify-center gap-2 text-muted text-xs">
            <Loader2 className="w-4 h-4 animate-spin text-primary" />
            <span>
              {isSubmitting ? "Evaluating hidden testcases…" : "Running public examples…"}
            </span>
          </div>
        )}

        {/* RUN TAB */}
        {!isRunning && !isSubmitting && activeTab === "run" && (
          <>
            {!runResult ? (
              <div className="h-full min-h-[90px] flex items-center justify-center text-[12px] text-muted-foreground">
                Press Run to test against public examples.
              </div>
            ) : !runResult.compiled ? (
              <div className="space-y-2">
                <div className="text-[12px] font-semibold text-error">
                  Compilation Error
                </div>
                <pre className="text-[11.5px] font-mono text-foreground whitespace-pre-wrap overflow-x-auto bg-background rounded p-3 border-l-2 border-error">
                  {runResult.compileError}
                </pre>
              </div>
            ) : (
              <div className="space-y-3">
                {/* Summary Line */}
                <div className="flex items-center justify-between gap-3">
                  <span
                    className={`text-[13px] font-semibold ${
                      runResult.allPassed ? "text-success" : "text-error"
                    }`}
                  >
                    {runResult.allPassed
                      ? "All examples passed"
                      : `${runResult.results.filter((r) => r.passed).length} of ${
                          runResult.results.length
                        } examples passed`}
                  </span>
                  <span className="text-[11.5px] font-mono text-muted-foreground tabular-nums">
                    {runResult.totalRuntimeMs} ms
                  </span>
                </div>

                {/* Case Selector Strip — subtle tonal buttons, no borders */}
                <div className="flex flex-wrap gap-1.5">
                  {runResult.results.map((r, i) => {
                    const selected = activeExample?.index === r.index;
                    return (
                      <button
                        key={r.index}
                        type="button"
                        onClick={() => setSelectedExampleIdx(i)}
                        className={`flex items-center gap-1.5 px-2.5 py-1 rounded text-[11.5px] font-medium transition-colors ${
                          selected
                            ? "bg-surface-active text-foreground-strong"
                            : "text-muted hover:text-foreground hover:bg-surface-hover"
                        }`}
                      >
                        <span
                          className={`w-1.5 h-1.5 rounded-full ${
                            r.passed ? "bg-success" : "bg-error"
                          }`}
                        />
                        <span>Case {i + 1}</span>
                      </button>
                    );
                  })}
                </div>

                {/* Selected Case Details — flat tonal blocks */}
                {activeExample && (
                  <div className="space-y-2 text-[12px]">
                    <div className="rounded bg-background px-3 py-2">
                      <div className="flex items-center justify-between text-[11px] text-muted-foreground mb-1">
                        <span>Input</span>
                        <span className="font-mono tabular-nums">
                          {activeExample.runtimeMs} ms
                        </span>
                      </div>
                      <code className="font-mono text-foreground-strong break-all">
                        {activeExample.input
                          .map(
                            (arg, idx) =>
                              `${question.inputs[idx]?.name ?? `arg${idx}`} = ${formatValue(arg)}`
                          )
                          .join(", ")}
                      </code>
                    </div>

                    <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
                      <div className="rounded bg-background px-3 py-2">
                        <div className="text-[11px] text-muted-foreground mb-1">Expected</div>
                        <code className="font-mono text-success break-all">
                          {formatValue(activeExample.expected)}
                        </code>
                      </div>
                      <div className="rounded bg-background px-3 py-2">
                        <div className="text-[11px] text-muted-foreground mb-1">Actual</div>
                        <code
                          className={`font-mono break-all ${
                            activeExample.error || !activeExample.passed
                              ? "text-error"
                              : "text-success"
                          }`}
                        >
                          {activeExample.error
                            ? activeExample.timedOut
                              ? "Time Limit Exceeded"
                              : "Runtime Error"
                            : formatValue(activeExample.actual)}
                        </code>
                      </div>
                    </div>

                    {activeExample.error && (
                      <pre className="rounded bg-background border-l-2 border-error px-3 py-2 font-mono text-[11.5px] text-error whitespace-pre-wrap overflow-x-auto">
                        {activeExample.error}
                      </pre>
                    )}

                    {activeExample.stdout.trim().length > 0 && (
                      <div className="rounded bg-background px-3 py-2">
                        <div className="text-[11px] text-muted-foreground mb-1">Stdout</div>
                        <pre className="font-mono text-[11.5px] text-foreground whitespace-pre-wrap overflow-x-auto">
                          {activeExample.stdout}
                        </pre>
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
          </>
        )}

        {/* SUBMIT TAB */}
        {!isRunning && !isSubmitting && activeTab === "submit" && (
          <>
            {!submitResult ? (
              <div className="h-full min-h-[90px] flex items-center justify-center text-[12px] text-muted-foreground">
                Press Submit to grade against hidden testcases.
              </div>
            ) : (
              <div className="space-y-4">
                {/* Verdict Line — thin left accent bar, no bordered box */}
                <div
                  className={`flex items-center justify-between gap-4 pl-3.5 border-l-2 ${
                    submitResult.status === "completed"
                      ? "border-success"
                      : submitResult.status === "partial"
                      ? "border-warning"
                      : "border-error"
                  }`}
                >
                  <div>
                    <div
                      className={`text-[13.5px] font-semibold ${
                        submitResult.status === "completed"
                          ? "text-success"
                          : submitResult.status === "partial"
                          ? "text-warning"
                          : "text-error"
                      }`}
                    >
                      {submitResult.status === "completed"
                        ? "Accepted"
                        : submitResult.status === "partial"
                        ? "Partially Accepted"
                        : !submitResult.compiled
                        ? "Compilation Error"
                        : "Submission Failed"}
                    </div>
                    <div className="text-[11.5px] text-muted mt-0.5 tabular-nums">
                      {submitResult.passedTestcases}/{submitResult.totalTestcases} passed ·{" "}
                      {submitResult.totalRuntimeMs} ms ·{" "}
                      {submitResult.language === "java" ? "Java" : "Python"}
                    </div>
                  </div>
                  <div className="text-right font-mono tabular-nums">
                    <div className="text-[16px] font-semibold text-foreground-strong leading-none">
                      {formatPoints(submitResult.totalQuestionScore)}{" "}
                      <span className="text-[11px] font-normal text-muted">pts</span>
                    </div>
                    <div
                      className={`text-[11px] mt-1 ${
                        submitResult.scoreDelta > 0
                          ? "text-success"
                          : submitResult.scoreDelta < 0
                          ? "text-error"
                          : "text-muted-foreground"
                      }`}
                    >
                      {submitResult.scoreDelta >= 0 ? "+" : ""}
                      {formatPoints(submitResult.scoreDelta)} Δ
                    </div>
                  </div>
                </div>

                {/* Inline Score Breakdown (replaces 4 bordered cards) */}
                <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-[11.5px] text-muted pb-3 border-b border-border tabular-nums">
                  <span>
                    Testcases{" "}
                    <span className="font-mono text-foreground-strong">
                      +{formatPoints(submitResult.testcasePoints)}
                    </span>
                  </span>
                  <span>
                    Bonus{" "}
                    <span
                      className={`font-mono ${
                        submitResult.questionBonus > 0 ? "text-success" : "text-muted-foreground"
                      }`}
                    >
                      +{formatPoints(submitResult.questionBonus)}
                    </span>
                  </span>
                  <span>
                    Time bonus{" "}
                    <span
                      className={`font-mono ${
                        submitResult.timeBonus > 0 ? "text-accent" : "text-muted-foreground"
                      }`}
                    >
                      +{formatPoints(submitResult.timeBonus)}
                    </span>
                  </span>
                  <span>
                    Penalty{" "}
                    <span
                      className={`font-mono ${
                        submitResult.negativeApplied > 0 ? "text-error" : "text-muted-foreground"
                      }`}
                    >
                      −{formatPoints(submitResult.negativeApplied)}
                    </span>
                  </span>
                </div>

                {submitResult.compileError && (
                  <pre className="rounded bg-background border-l-2 border-error px-3 py-2 font-mono text-[11.5px] text-foreground whitespace-pre-wrap overflow-x-auto">
                    {submitResult.compileError}
                  </pre>
                )}

                {!submitResult.compileError && submitResult.runtimeError && (
                  <pre className="rounded bg-background border-l-2 border-error px-3 py-2 font-mono text-[11.5px] text-foreground whitespace-pre-wrap overflow-x-auto">
                    {submitResult.runtimeError}
                  </pre>
                )}

                {/* Calm Borderless Tonal Hidden Testcase Grid (failure reasons saved in log file only) */}
                <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-1.5">
                  {submitResult.results.map((tc) => (
                    <div
                      key={tc.index}
                      className="flex items-center justify-between px-2.5 py-1.5 rounded bg-background text-[12px]"
                    >
                      <div className="flex items-center gap-1.5 min-w-0">
                        {tc.passed ? (
                          <Check className="w-3.5 h-3.5 text-success shrink-0" strokeWidth={2} />
                        ) : (
                          <X className="w-3.5 h-3.5 text-error shrink-0" strokeWidth={2} />
                        )}
                        <span className="text-foreground truncate">
                          Test {tc.index + 1}
                        </span>
                      </div>
                      <span className="font-mono text-[11px] text-muted tabular-nums shrink-0">
                        {formatPoints(tc.pointsEarned)}/{formatPoints(tc.maxPoints)}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </>
        )}

        {/* HISTORY TAB */}
        {!isRunning && !isSubmitting && activeTab === "history" && (
          <>
            {history.length === 0 ? (
              <div className="h-full min-h-[90px] flex items-center justify-center text-[12px] text-muted-foreground">
                No submissions yet.
              </div>
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full text-[12px] border-collapse">
                  <thead>
                    <tr className="border-b border-border text-[11px] text-muted-foreground text-left">
                      <th className="py-1.5 pr-3 font-medium">Status</th>
                      <th className="py-1.5 pr-3 font-medium">Language</th>
                      <th className="py-1.5 pr-3 font-medium">Passed</th>
                      <th className="py-1.5 pr-3 font-medium">Score</th>
                      <th className="py-1.5 pr-3 font-medium">Time</th>
                      <th className="py-1.5 font-medium">Submitted</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-border">
                    {history.map((item) => (
                      <tr key={item.id} className="hover:bg-surface-hover transition-colors">
                        <td className="py-2 pr-3 font-medium">
                          <span
                            className={
                              item.status === "completed"
                                ? "text-success"
                                : item.status === "partial"
                                ? "text-warning"
                                : "text-error"
                            }
                          >
                            {item.status === "completed"
                              ? "Accepted"
                              : item.status === "partial"
                              ? "Partial"
                              : item.compileError
                              ? "Compile Error"
                              : "Failed"}
                          </span>
                        </td>
                        <td className="py-2 pr-3 text-muted capitalize">{item.language}</td>
                        <td className="py-2 pr-3 font-mono tabular-nums">
                          {item.passedTestcases}/{item.totalTestcases}
                        </td>
                        <td className="py-2 pr-3 font-mono font-medium text-foreground-strong tabular-nums">
                          {formatPoints(item.effectiveScore)} pts
                        </td>
                        <td className="py-2 pr-3 font-mono text-muted-foreground tabular-nums">
                          {item.runtimeMs} ms
                        </td>
                        <td className="py-2 text-muted-foreground text-[11px] tabular-nums">
                          {formatTimestamp(item.createdAt)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
};
