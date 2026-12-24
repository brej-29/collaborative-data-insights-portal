import { AskIcon, DataIcon, LogoMark, MoonIcon, SunIcon } from "./Icons";

export type Theme = "light" | "dark";

export function Rail({ theme, onToggleTheme, onSettings }: { theme: Theme; onToggleTheme: () => void; onSettings: () => void }) {
  return (
    <nav className="rail" aria-label="Main">
      <div className="rail__logo">
        <LogoMark />
      </div>
      <button className="rail__btn" aria-label="Data" aria-current="page">
        <DataIcon />
      </button>
      <button className="rail__btn" aria-label="Asking questions: settings" title="Asking questions: settings" onClick={onSettings}>
        <AskIcon />
      </button>
      <button
        className="rail__btn rail__btn--theme"
        onClick={onToggleTheme}
        aria-label={theme === "dark" ? "Switch to light theme" : "Switch to dark theme"}
      >
        {theme === "dark" ? <SunIcon /> : <MoonIcon />}
      </button>
    </nav>
  );
}
