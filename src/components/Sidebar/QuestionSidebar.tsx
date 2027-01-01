import React from "react";
import {
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Circle,
  CircleAlert,
  CircleDot,
} from "lucide-react";
import type { PublicQuestion, QuestionScoreState, QuestionStatus } from "../../types";
import { formatPoints, modKey } from "../../utils/formatters";
import { DifficultyBadge } from "../Common/DifficultyBadge";

interface QuestionSidebarProps {
  questions: PublicQuestion[];
  scores: QuestionScoreState[];
  currentIndex: number;
  onSelect: (index: number) => void;
  onPrev: () => void;
  onNext: () => void;
}

const StatusIcon: React.FC<{ status: QuestionStatus }> = ({ status }) => {
  switch (status) {
    case "completed":
      return <CheckCircle2 className="w-3.5 h-3.5 text-success shrink-0" strokeWidth={1.75} />;
    case "partial":
      return <CircleDot className="w-3.5 h-3.5 text-warning shrink-0" strokeWidth={1.75} />;
    case "attempted":
      return <CircleAlert className="w-3.5 h-3.5 text-error shrink-0" strokeWidth={1.75} />;
    default:
      return <Circle className="w-3.5 h-3.5 text-muted-foreground shrink-0" strokeWidth={1.5} />;
  }
};

export const QuestionSidebar: React.FC<QuestionSidebarProps> = ({
  questions,
  scores,
  currentIndex,
  onSelect,
  onPrev,
  onNext,
}) => {
  const completedCount = scores.filter((s) => s.status === "completed").length;

  return (
    <aside className="h-full flex flex-col bg-surface select-none min-w-0">
      {/* Header */}
      <div className="h-9 flex items-center justify-between px-3.5 border-b border-border shrink-0">
        <span className="text-[11.5px] font-medium text-muted">Questions</span>
        <span className="text-[11px] font-mono text-muted-foreground tabular-nums">
          {completedCount}/{questions.length}
        </span>
      </div>

      {/* Question List — tonal fill + 2px left accent bar, zero box borders */}
      <nav className="flex-1 overflow-y-auto py-1">
        {questions.map((q, idx) => {
          const score = scores[idx];
          const status: QuestionStatus = score?.status ?? "not_attempted";
          const isCurrent = idx === currentIndex;
          const pts = score?.effectiveScore ?? 0;
          const maxPts = q.maxTestcasePoints + q.bonusPoints;

          return (
            <button
              key={q.index}
              type="button"
              onClick={() => onSelect(idx)}
              className={`relative w-full flex items-start gap-2.5 px-3.5 py-2.5 text-left transition-colors ${
                isCurrent
                  ? "bg-surface-active text-foreground-strong"
                  : "hover:bg-surface-hover text-foreground"
              }`}
            >
              {isCurrent && (
                <span
                  className="absolute left-0 top-1.5 bottom-1.5 w-[2px] rounded-r bg-primary"
                  aria-hidden="true"
                />
              )}
              <div className="mt-0.5">
                <StatusIcon status={status} />
              </div>
              <div className="flex-1 min-w-0">
                <div className="flex items-baseline gap-1.5 min-w-0">
                  <span className="text-[11px] font-mono text-muted-foreground tabular-nums shrink-0">
                    {idx + 1}.
                  </span>
                  <span className="text-[12.5px] font-medium truncate">{q.question}</span>
                </div>
                <div className="flex items-center justify-between gap-2 mt-1">
                  <DifficultyBadge difficulty={q.difficulty} compact />
                  <span
                    className={`font-mono text-[11px] tabular-nums shrink-0 ${
                      pts > 0
                        ? "text-success"
                        : pts < 0
                        ? "text-error"
                        : "text-muted-foreground"
                    }`}
                  >
                    {formatPoints(pts)}/{formatPoints(maxPts)}
                  </span>
                </div>
              </div>
            </button>
          );
        })}
      </nav>

      {/* Flat Hairline-Separated Prev / Next Strip */}
      <div className="flex items-center border-t border-border divide-x divide-border shrink-0">
        <button
          type="button"
          onClick={onPrev}
          disabled={currentIndex <= 0}
          title={`Previous Question (${modKey}+[)`}
          className="flex-1 flex items-center justify-center gap-1 py-2 text-[11.5px] font-medium text-muted hover:text-foreground-strong hover:bg-surface-hover disabled:opacity-35 disabled:cursor-not-allowed transition-colors"
        >
          <ChevronLeft className="w-3.5 h-3.5" strokeWidth={1.75} />
          <span>Prev</span>
        </button>
        <button
          type="button"
          onClick={onNext}
          disabled={currentIndex >= questions.length - 1}
          title={`Next Question (${modKey}+])`}
          className="flex-1 flex items-center justify-center gap-1 py-2 text-[11.5px] font-medium text-muted hover:text-foreground-strong hover:bg-surface-hover disabled:opacity-35 disabled:cursor-not-allowed transition-colors"
        >
          <span>Next</span>
          <ChevronRight className="w-3.5 h-3.5" strokeWidth={1.75} />
        </button>
      </div>
    </aside>
  );
};
