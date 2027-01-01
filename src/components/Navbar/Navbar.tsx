import React from "react";
import {
  Command,
  Lock,
  Maximize2,
  Minimize2,
  Settings,
} from "lucide-react";
import { VexelLogo } from "../Common/VexelLogo";
import { formatHMS, formatPoints, modKey } from "../../utils/formatters";

interface NavbarProps {
  quizName: string;
  systemClock: string;
  elapsedMs: number;
  bonusRemainingMs: number;
  bonusExpired: boolean;
  totalPoints: number;
  isFullscreen: boolean;
  fullscreenLocked: boolean;
  onToggleFullscreen: () => void;
  onOpenCommandPalette: () => void;
  onOpenSettings: () => void;
}

export const Navbar: React.FC<NavbarProps> = ({
  quizName,
  systemClock,
  elapsedMs,
  bonusRemainingMs,
  bonusExpired,
  totalPoints,
  isFullscreen,
  fullscreenLocked,
  onToggleFullscreen,
  onOpenCommandPalette,
  onOpenSettings,
}) => {
  return (
    <header className="h-navbar flex items-center justify-between gap-4 px-3.5 bg-surface border-b border-border shrink-0 select-none">
      {/* Left: Brand & Quiz Title */}
      <div className="flex items-center gap-2.5 min-w-0">
        <VexelLogo size={20} showWordmark wordmarkClassName="text-[12.5px] tracking-[0.12em]" />
        <span className="text-border-strong select-none">/</span>
        <span
          className="text-[12.5px] font-medium text-muted truncate max-w-[220px] xl:max-w-[340px]"
          title={quizName}
        >
          {quizName}
        </span>
      </div>

      {/* Center: Quiet Typographic Telemetry Strip (zero bordered pills) */}
      <div className="flex items-center gap-3 text-[12px] shrink-0">
        <span
          className="hidden md:inline font-mono text-muted tabular-nums"
          title="Current local system time"
        >
          {systemClock}
        </span>

        <span className="hidden md:inline w-px h-3 bg-border" aria-hidden="true" />

        <div
          className="flex items-center gap-1.5"
          title="Elapsed quiz time (pauses when VEXEL is closed)"
        >
          <span className="hidden lg:inline text-[11px] text-muted-foreground">Elapsed</span>
          <span className="font-mono text-foreground-strong tabular-nums">
            {formatHMS(elapsedMs)}
          </span>
        </div>

        <span className="w-px h-3 bg-border" aria-hidden="true" />

        <div
          className="flex items-center gap-1.5"
          title={
            bonusExpired
              ? "Time-based bonus window has expired"
              : "Remaining time for time-based bonus points"
          }
        >
          <span className="hidden lg:inline text-[11px] text-muted-foreground">Bonus</span>
          {bonusExpired ? (
            <span className="text-[11.5px] font-medium text-error">Expired</span>
          ) : (
            <span className="font-mono text-accent tabular-nums">
              {formatHMS(bonusRemainingMs)}
            </span>
          )}
        </div>
      </div>

      {/* Right: Score & Minimal Icon Controls */}
      <div className="flex items-center gap-1 shrink-0">
        <div
          className="flex items-baseline gap-1 pr-2.5 mr-1 border-r border-border"
          title="Total accumulated points"
        >
          <span className="font-mono text-[13px] font-semibold text-foreground-strong tabular-nums">
            {formatPoints(totalPoints)}
          </span>
          <span className="text-[11px] text-muted">pts</span>
        </div>

        <button
          type="button"
          onClick={onOpenCommandPalette}
          title={`Command Palette (${modKey}+Shift+P)`}
          aria-label="Command Palette"
          className="hidden sm:flex items-center justify-center w-7 h-7 rounded text-muted hover:text-foreground-strong hover:bg-surface-hover transition-colors"
        >
          <Command className="w-3.5 h-3.5" strokeWidth={1.75} />
        </button>

        <button
          type="button"
          onClick={onToggleFullscreen}
          title={
            fullscreenLocked
              ? "Fullscreen is locked (unlock in Settings)"
              : isFullscreen
              ? "Exit Fullscreen (F11)"
              : "Enter Fullscreen (F11)"
          }
          aria-label="Toggle Fullscreen"
          className={`flex items-center justify-center w-7 h-7 rounded transition-colors ${
            fullscreenLocked
              ? "text-warning hover:bg-warning-soft"
              : "text-muted hover:text-foreground-strong hover:bg-surface-hover"
          }`}
        >
          {fullscreenLocked ? (
            <Lock className="w-3.5 h-3.5" strokeWidth={1.75} />
          ) : isFullscreen ? (
            <Minimize2 className="w-3.5 h-3.5" strokeWidth={1.75} />
          ) : (
            <Maximize2 className="w-3.5 h-3.5" strokeWidth={1.75} />
          )}
        </button>

        <button
          type="button"
          onClick={onOpenSettings}
          title={`Settings (${modKey}+,)`}
          aria-label="Settings"
          className="flex items-center justify-center w-7 h-7 rounded text-muted hover:text-foreground-strong hover:bg-surface-hover transition-colors"
        >
          <Settings className="w-3.5 h-3.5" strokeWidth={1.75} />
        </button>
      </div>
    </header>
  );
};
