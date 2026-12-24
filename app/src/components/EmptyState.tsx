import { motion } from "motion/react";

export function EmptyState({ busy, onPick, onExample }: { busy: boolean; onPick: () => void; onExample: () => void }) {
  return (
    <div className="empty">
      <motion.section
        className="dropzone"
        initial={{ opacity: 0, y: 24, scale: 0.98 }}
        animate={{ opacity: 1, y: 0, scale: 1 }}
        transition={{ type: "spring", stiffness: 180, damping: 22 }}
      >
        <SparkLine />
        <span className="mono-label">Bring your data</span>
        <h1>Drop in a spreadsheet. Get answers you can read.</h1>
        <p>
          Excel and CSV files work, including exports with titles and totals. Everything stays on this computer:
          the file is copied into a private workspace and never uploaded.
        </p>
        <button className="btn" onClick={onPick} disabled={busy}>
          {busy ? "Reading your file…" : "Choose a file"}
        </button>
        <button className="link-btn" onClick={onExample} disabled={busy}>
          Try it with an example bakery
        </button>
        <span className="muted" style={{ fontSize: 12 }}>
          or drag it anywhere onto this window
        </span>
      </motion.section>
    </div>
  );
}

/** The welcome illustration: a line that draws itself, dips, then climbs. */
function SparkLine() {
  const d = "M10,60 C40,60 50,48 80,48 C110,48 120,84 150,84 C180,84 190,40 220,40 C250,40 260,18 290,18";
  return (
    <svg width="300" height="100" viewBox="0 0 300 100" aria-hidden="true">
      <motion.path
        d={d}
        fill="none"
        stroke="var(--acc)"
        strokeWidth="3"
        strokeLinecap="round"
        initial={{ pathLength: 0 }}
        animate={{ pathLength: 1 }}
        transition={{ duration: 1.6, ease: [0.6, 0, 0.2, 1], delay: 0.2 }}
        style={{ filter: "drop-shadow(0 0 6px var(--glow))" }}
      />
      <motion.circle
        cx="150"
        cy="84"
        r="7"
        fill="var(--tile)"
        stroke="var(--hot)"
        strokeWidth="3"
        initial={{ scale: 0 }}
        animate={{ scale: 1 }}
        transition={{ type: "spring", stiffness: 400, damping: 12, delay: 1.1 }}
      />
      <motion.circle
        cx="290"
        cy="18"
        r="5"
        fill="var(--acc)"
        initial={{ scale: 0 }}
        animate={{ scale: 1 }}
        transition={{ type: "spring", stiffness: 400, damping: 12, delay: 1.7 }}
      />
    </svg>
  );
}
