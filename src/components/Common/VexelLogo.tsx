import React from "react";
import vexelLogoUrl from "../../assets/vexel-logo.svg";

interface VexelLogoProps {
  size?: number;
  className?: string;
  showWordmark?: boolean;
  wordmarkClassName?: string;
}

/**
 * Renders the exact official VEXEL logo asset preserving original aspect ratio.
 */
export const VexelLogo: React.FC<VexelLogoProps> = ({
  size = 28,
  className = "",
  showWordmark = false,
  wordmarkClassName = "",
}) => {
  return (
    <span className={`inline-flex items-center gap-2 select-none shrink-0 ${className}`}>
      <img
        src={vexelLogoUrl}
        alt="VEXEL Logo"
        width={size}
        height={size}
        style={{ width: size, height: size }}
        className="object-contain rounded-sm shrink-0"
        draggable={false}
      />
      {showWordmark && (
        <span
          className={`font-bold tracking-[0.14em] text-foreground-strong leading-none ${wordmarkClassName}`}
        >
          VEXEL
        </span>
      )}
    </span>
  );
};
