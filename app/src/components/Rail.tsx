import { AskIcon, BoardsIcon, DataIcon, LogoMark, MoonIcon, SunIcon } from "./Icons";

export type Theme = "light" | "dark";

export function Rail({ theme, onToggleTheme }: { theme: Theme; onToggleTheme: () => void }) {
  return (
    <nav className="rail" aria-label="Main">
      <div className="rail__logo">
        <LogoMark />
      </div>
      <button className="rail__btn" aria-label="Data" aria-current="page">
        <DataIcon />
      </button>
      <button className="rail__btn" aria-label="Ask (coming soon)" title="Ask (coming soon)" disabled>
        <AskIcon />
      </button>
      <button className="rail__btn" aria-label="Boards (coming soon)" title="Boards (coming soon)" disabled>
        <BoardsIcon />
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
