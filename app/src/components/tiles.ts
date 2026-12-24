import type { Variants } from "motion/react";

/** Tiles rise in one after another. */
export const tiles: Variants = {
  hidden: { opacity: 0, y: 16, scale: 0.985 },
  shown: (i: number) => ({
    opacity: 1,
    y: 0,
    scale: 1,
    transition: { type: "spring", stiffness: 170, damping: 20, delay: 0.08 * i },
  }),
};
