export type Language = "java" | "python";

export type ThemeMode =
  | "obsidian"
  | "catppuccin-mocha"
  | "ayu-dark"
  | "github-dark"
  | "tokyo-night"
  | "one-dark"
  | "dracula"
  | "gruvbox-dark"
  | "github-light"
  | "catppuccin-latte"
  | "dark"
  | "light";

export type QuestionStatus =
  | "not_attempted"
  | "attempted"
  | "partial"
  | "completed";

export type SaveStatus = "saved" | "saving" | "unsaved" | "error";

export interface InputParam {
  dataType: string;
  name: string;
}

export interface PublicExample {
  input: unknown[];
  output: unknown;
  explanation?: string;
}

export type Difficulty = "Easy" | "Medium" | "Hard";

/**
 * Public question view sent from Rust backend to the frontend.
 * Hidden testcases and their expected outputs are NEVER exposed to the frontend.
 */
export interface PublicQuestion {
  index: number;
  question: string;
  difficulty: Difficulty;
  description: string;
  className: string;
  returnType: string;
  inputs: InputParam[];
  examples: PublicExample[];
  hiddenTestcaseCount: number;
  maxTestcasePoints: number;
  bonusPoints: number;
  negatives: number;
}

export interface QuestionScoreState {
  questionIndex: number;
  status: QuestionStatus;
  testcasePoints: number;
  questionBonus: number;
  timeBonus: number;
  negativeApplied: number;
  effectiveScore: number;
  passedTestcases: number;
  totalTestcases: number;
  attempts: number;
  firstCompletedElapsedMs: number | null;
  lastSubmittedAt: string | null;
}

export interface QuizState {
  hasPack: boolean;
  packId: string | null;
  sourcePath: string | null;
  name: string;
  bonusTimeMinutes: number;
  bonusPointsPerQuestion: number;
  questions: PublicQuestion[];
  questionScores: QuestionScoreState[];
  currentQuestionIndex: number;
  selectedLanguage: Language;
  quizStarted: boolean;
  quizStartedAtMs: number;
  serverNowMs: number;
  elapsedMs: number;
  bonusRemainingMs: number;
  bonusExpired: boolean;
  totalQuestionPoints: number;
  totalManualPoints: number;
  totalPoints: number;
}

export interface ValidationErrorItem {
  path: string;
  message: string;
}

export interface ImportPackResponse {
  ok: boolean;
  errors: ValidationErrorItem[];
  state?: QuizState;
}

export interface ExampleRunResult {
  index: number;
  input: unknown[];
  expected: unknown;
  actual: unknown;
  actualRaw: string;
  passed: boolean;
  runtimeMs: number;
  stdout: string;
  stderr: string;
  error: string | null;
  timedOut: boolean;
}

export interface RunExamplesResponse {
  language: Language;
  compiled: boolean;
  compileError: string | null;
  results: ExampleRunResult[];
  allPassed: boolean;
  totalRuntimeMs: number;
}

export interface HiddenTestcaseSummaryItem {
  index: number;
  passed: boolean;
  runtimeMs: number;
  pointsEarned: number;
  maxPoints: number;
  errorType: string | null;
}

export interface SubmitSolutionResponse {
  language: Language;
  compiled: boolean;
  compileError: string | null;
  runtimeError: string | null;
  totalTestcases: number;
  passedTestcases: number;
  failedTestcases: number;
  results: HiddenTestcaseSummaryItem[];
  testcasePoints: number;
  questionBonus: number;
  negativeApplied: number;
  timeBonus: number;
  totalQuestionScore: number;
  previousQuestionScore: number;
  scoreDelta: number;
  newTotalPoints: number;
  status: QuestionStatus;
  totalRuntimeMs: number;
  bonusTimeEligible: boolean;
  submittedAt: string;
}

export interface SubmissionHistoryItem {
  id: number;
  questionIndex: number;
  language: Language;
  passedTestcases: number;
  totalTestcases: number;
  testcasePoints: number;
  questionBonus: number;
  timeBonus: number;
  negativeApplied: number;
  effectiveScore: number;
  status: QuestionStatus;
  compileError: string | null;
  runtimeMs: number;
  createdAt: string;
}

export interface ManualAdjustment {
  id: number;
  delta: number;
  reason: string;
  createdAt: string;
}

export interface AppSettings {
  theme: ThemeMode;
  autocomplete: boolean;
  autoFormat: boolean;
  fontSize: number;
  tabSize: number;
  wordWrap: boolean;
  minimap: boolean;
  fullscreenLocked: boolean;
  startupFullscreen: boolean;
  confirmBeforeReset: boolean;
  methodName: string;
  customJavaPath: string;
  customJavacPath: string;
  customPythonPath: string;
}

export interface DependencyInfo {
  id: "java_jre" | "java_jdk" | "python";
  name: string;
  installed: boolean;
  compatible: boolean;
  version: string | null;
  path: string | null;
  requiredVersion: string;
  recommendedVersion: string;
  isCustomPath: boolean;
  message: string;
}

export interface DependencyReport {
  os: "macos" | "windows" | "linux";
  arch: string;
  javaJre: DependencyInfo;
  javaJdk: DependencyInfo;
  python: DependencyInfo;
  javaReady: boolean;
  pythonReady: boolean;
}

export interface InstallerPlan {
  dependency: "java" | "python";
  displayName: string;
  version: string;
  filename: string;
  downloadUrl: string;
  officialPageUrl: string;
  sha256: string | null;
  sizeBytes: number | null;
  canAutoDownload: boolean;
  manualInstructions: string;
}

export interface DownloadResult {
  filePath: string;
  verifiedSha256: boolean | null;
  computedSha256: string;
  expectedSha256: string | null;
  sizeBytes: number;
}

export interface DownloadProgressPayload {
  dependency: string;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
  stage: "fetching_metadata" | "downloading" | "verifying" | "complete" | "error";
  message: string;
}

export interface CommandPaletteAction {
  id: string;
  label: string;
  category: string;
  shortcut?: string;
  disabled?: boolean;
  action: () => void;
}

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string | null;
  updateAvailable: boolean;
  hasRelease: boolean;
  releaseName: string | null;
  releaseNotes: string | null;
  releaseUrl: string;
  publishedAt: string | null;
  assetName: string | null;
  assetDownloadUrl: string | null;
  assetSizeBytes: number | null;
  assetSha256: string | null;
  message: string;
}

export interface UpdateDownloadResult {
  filePath: string;
  verifiedSha256: boolean | null;
  computedSha256: string;
  sizeBytes: number;
}

export interface UpdateProgressPayload {
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
  stage: string;
  message: string;
}
