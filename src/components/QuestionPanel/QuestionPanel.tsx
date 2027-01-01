import React from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import rehypeHighlight from "rehype-highlight";
import { Check } from "lucide-react";
import type { Language, PublicQuestion, QuestionScoreState } from "../../types";
import { formatSignature } from "../../utils/templates";
import { formatPoints, formatValue } from "../../utils/formatters";
import { DifficultyBadge } from "../Common/DifficultyBadge";

interface QuestionPanelProps {
  question: PublicQuestion;
  score: QuestionScoreState | undefined;
  language: Language;
  bonusPointsPerQuestion: number;
  methodName: string;
}

export const QuestionPanel: React.FC<QuestionPanelProps> = ({
  question,
  score,
  language,
  bonusPointsPerQuestion,
  methodName,
}) => {
  const status = score?.status ?? "not_attempted";

  return (
    <section className="h-full flex flex-col bg-background min-w-0">
      {/* Clean Header */}
      <div className="h-9 flex items-center justify-between gap-2 px-5 border-b border-border bg-surface shrink-0">
        <div className="flex items-center gap-2 min-w-0">
          <span className="text-[11.5px] font-mono text-muted-foreground tabular-nums shrink-0">
            {question.index + 1}.
          </span>
          <h2 className="text-[13px] font-semibold tracking-tight text-foreground-strong truncate">
            {question.question}
          </h2>
          <span className="text-muted-foreground/50 select-none">·</span>
          <DifficultyBadge difficulty={question.difficulty} compact />
        </div>

        {status === "completed" && (
          <span className="inline-flex items-center gap-1 text-[11.5px] font-medium text-success shrink-0">
            <Check className="w-3.5 h-3.5" strokeWidth={2} />
            Solved
          </span>
        )}
      </div>

      {/* Scrollable Content — typography & whitespace over bordered boxes */}
      <div className="flex-1 overflow-y-auto px-6 py-5 space-y-6 select-text max-w-3xl">
        {/* Single Quiet Inline Scoring Summary (replaces 5 colored chips) */}
        <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[12px] text-muted pb-3 border-b border-border">
          <span className="font-mono text-foreground-strong tabular-nums">
            {formatPoints(question.maxTestcasePoints)} pts
          </span>
          {question.bonusPoints > 0 && (
            <>
              <span className="text-muted-foreground">·</span>
              <span className="tabular-nums">
                +{formatPoints(question.bonusPoints)} perfect bonus
              </span>
            </>
          )}
          {bonusPointsPerQuestion > 0 && (
            <>
              <span className="text-muted-foreground">·</span>
              <span className="tabular-nums">
                +{formatPoints(bonusPointsPerQuestion)} time bonus
              </span>
            </>
          )}
          {question.negatives > 0 && (
            <>
              <span className="text-muted-foreground">·</span>
              <span className="text-error/90 tabular-nums">
                −{formatPoints(question.negatives)} penalty
              </span>
            </>
          )}
          <span className="text-muted-foreground">·</span>
          <span>
            {question.hiddenTestcaseCount} hidden test
            {question.hiddenTestcaseCount === 1 ? "" : "s"}
          </span>
        </div>

        {/* Markdown Problem Statement */}
        <div className="vexel-markdown">
          <ReactMarkdown remarkPlugins={[remarkGfm]} rehypePlugins={[rehypeHighlight]}>
            {question.description}
          </ReactMarkdown>
        </div>

        {/* Signature & Parameters — flat hairline-separated specification list */}
        <div className="space-y-2.5 pt-2">
          <div className="flex items-baseline justify-between gap-2">
            <h3 className="text-[12px] font-semibold text-foreground-strong">
              Signature
            </h3>
            <span className="text-[11px] font-mono text-muted-foreground">
              {language === "java" ? "Java" : "Python"} · class {question.className}
            </span>
          </div>
          <div className="px-3.5 py-2.5 rounded bg-surface-elevated border-l-2 border-primary overflow-x-auto">
            <code className="font-mono text-[12px] text-foreground-strong whitespace-nowrap">
              {formatSignature(question, language, methodName)}
            </code>
          </div>
          <div className="divide-y divide-border text-[12px] pt-1">
            {question.inputs.map((inp) => (
              <div
                key={inp.name}
                className="flex items-center justify-between gap-4 py-1.5"
              >
                <code className="font-mono text-foreground-strong">{inp.name}</code>
                <code className="font-mono text-[11.5px] text-muted">{inp.dataType}</code>
              </div>
            ))}
            <div className="flex items-center justify-between gap-4 py-1.5">
              <span className="text-muted text-[11.5px]">Returns</span>
              <code className="font-mono text-[11.5px] text-success">
                {question.returnType}
              </code>
            </div>
          </div>
        </div>

        {/* Public Examples — calm left-ruled blocks, zero nested boxes */}
        {question.examples.length > 0 && (
          <div className="space-y-4 pt-2">
            <h3 className="text-[12px] font-semibold text-foreground-strong">
              Examples
            </h3>
            {question.examples.map((ex, idx) => (
              <div key={idx} className="space-y-1.5 pl-3.5 border-l-2 border-border-strong">
                <div className="text-[11.5px] font-medium text-muted">
                  Example {idx + 1}
                </div>
                <div className="space-y-1 font-mono text-[12px]">
                  <div>
                    <span className="text-muted-foreground font-sans mr-2">Input</span>
                    <span className="text-foreground-strong">
                      {ex.input
                        .map((arg, aIdx) => {
                          const paramName = question.inputs[aIdx]?.name ?? `arg${aIdx}`;
                          return `${paramName} = ${formatValue(arg)}`;
                        })
                        .join(", ")}
                    </span>
                  </div>
                  <div>
                    <span className="text-muted-foreground font-sans mr-2">Output</span>
                    <span className="text-success">{formatValue(ex.output)}</span>
                  </div>
                </div>
                {ex.explanation && ex.explanation.trim().length > 0 && (
                  <p className="text-[12px] text-muted leading-relaxed pt-0.5">
                    {ex.explanation}
                  </p>
                )}
              </div>
            ))}
          </div>
        )}
      </div>
    </section>
  );
};
