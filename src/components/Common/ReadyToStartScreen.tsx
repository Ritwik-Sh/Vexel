import React from "react";
import { Loader2, Play } from "lucide-react";
import type { QuizState } from "../../types";
import { formatPoints } from "../../utils/formatters";
import { DifficultyBadge } from "./DifficultyBadge";
import { VexelLogo } from "./VexelLogo";

interface ReadyToStartScreenProps {
  quizState: QuizState;
  isStarting: boolean;
  onStart: () => void;
  onChangeFile: () => void;
}

export const ReadyToStartScreen: React.FC<ReadyToStartScreenProps> = ({
  quizState,
  isStarting,
  onStart,
  onChangeFile,
}) => {
  const easyCount = quizState.questions.filter((q) => q.difficulty === "Easy").length;
  const medCount = quizState.questions.filter((q) => q.difficulty === "Medium").length;
  const hardCount = quizState.questions.filter((q) => q.difficulty === "Hard").length;
  const totalPossible = quizState.questions.reduce(
    (sum, q) => sum + q.maxTestcasePoints + q.bonusPoints,
    0
  );

  return (
    <div className="h-full w-full flex items-center justify-center bg-background px-8 py-10 overflow-y-auto">
      {/* Open-canvas asymmetric layout — zero 3-card grid boilerplate */}
      <div className="w-full max-w-3xl grid grid-cols-1 md:grid-cols-[1.35fr_1fr] gap-12 md:gap-16 items-start animate-fade-in">
        {/* Left: Quiz Title & Start Action */}
        <div className="space-y-6">
          <div className="space-y-3">
            <VexelLogo size={32} showWordmark wordmarkClassName="text-[14px] tracking-[0.14em]" />
            <h1 className="text-[24px] font-semibold tracking-tight text-foreground-strong leading-tight pt-1">
              {quizState.name}
            </h1>
            <p className="text-[13px] text-muted leading-relaxed max-w-sm">
              Elapsed and bonus timers begin when you start, and pause
              automatically whenever the app is closed.
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-3 pt-1">
            <button
              type="button"
              disabled={isStarting}
              onClick={onStart}
              className="inline-flex items-center gap-2 px-5 py-2 rounded bg-primary hover:bg-primary-hover text-primary-foreground text-[13px] font-medium transition-colors disabled:opacity-55"
            >
              {isStarting ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Play className="w-3.5 h-3.5 fill-current" />
              )}
              <span>{isStarting ? "Starting…" : "Start Quiz"}</span>
            </button>

            <button
              type="button"
              disabled={isStarting}
              onClick={onChangeFile}
              className="px-3 py-2 text-[12.5px] font-medium text-muted hover:text-foreground-strong transition-colors"
            >
              Change file
            </button>
          </div>
        </div>

        {/* Right: Hairline-Divided Assessment Overview */}
        <div className="md:border-l md:border-border md:pl-10 space-y-3 pt-1">
          <span className="text-[12px] font-medium text-foreground-strong block">
            Overview
          </span>

          <div className="divide-y divide-border text-[12.5px]">
            <div className="flex items-center justify-between py-2.5">
              <span className="text-muted">Questions</span>
              <span className="font-mono text-foreground-strong tabular-nums">
                {quizState.questions.length}
              </span>
            </div>

            <div className="flex items-center justify-between py-2.5 gap-3">
              <span className="text-muted">Difficulty</span>
              <div className="flex items-center gap-2.5 tabular-nums">
                {easyCount > 0 && (
                  <span className="inline-flex items-center gap-1">
                    <DifficultyBadge difficulty="Easy" compact />
                    <span className="font-mono text-[11.5px] text-muted">{easyCount}</span>
                  </span>
                )}
                {medCount > 0 && (
                  <span className="inline-flex items-center gap-1">
                    <DifficultyBadge difficulty="Medium" compact />
                    <span className="font-mono text-[11.5px] text-muted">{medCount}</span>
                  </span>
                )}
                {hardCount > 0 && (
                  <span className="inline-flex items-center gap-1">
                    <DifficultyBadge difficulty="Hard" compact />
                    <span className="font-mono text-[11.5px] text-muted">{hardCount}</span>
                  </span>
                )}
              </div>
            </div>

            <div className="flex items-center justify-between py-2.5">
              <span className="text-muted">Bonus window</span>
              <span className="font-mono text-foreground-strong tabular-nums">
                {formatPoints(quizState.bonusTimeMinutes)} min
              </span>
            </div>

            {quizState.bonusPointsPerQuestion > 0 && (
              <div className="flex items-center justify-between py-2.5">
                <span className="text-muted">Time bonus</span>
                <span className="font-mono text-accent tabular-nums">
                  +{formatPoints(quizState.bonusPointsPerQuestion)} / q
                </span>
              </div>
            )}

            <div className="flex items-center justify-between py-2.5">
              <span className="text-muted">Base points</span>
              <span className="font-mono text-foreground-strong tabular-nums">
                {formatPoints(totalPossible)} pts
              </span>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
