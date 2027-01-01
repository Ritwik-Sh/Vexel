import React from "react";
import type { Difficulty } from "../../types";

interface DifficultyBadgeProps {
  difficulty: Difficulty;
  compact?: boolean;
  className?: string;
}

const TEXT_MAP: Record<Difficulty, string> = {
  Easy: "text-success",
  Medium: "text-warning",
  Hard: "text-error",
};

const DOT_MAP: Record<Difficulty, string> = {
  Easy: "bg-success",
  Medium: "bg-warning",
  Hard: "bg-error",
};

/**
 * Minimal, borderless difficulty indicator — quiet colored dot and text label.
 */
export const DifficultyBadge: React.FC<DifficultyBadgeProps> = ({
  difficulty,
  compact = false,
  className = "",
}) => {
  return (
    <span
      className={`inline-flex items-center gap-1.5 font-medium leading-none whitespace-nowrap shrink-0 ${
        compact ? "text-[11px]" : "text-[11.5px]"
      } ${TEXT_MAP[difficulty]} ${className}`}
      title={`Difficulty: ${difficulty}`}
    >
      <span className={`w-1.5 h-1.5 rounded-full shrink-0 ${DOT_MAP[difficulty]}`} />
      <span>{difficulty}</span>
    </span>
  );
};
