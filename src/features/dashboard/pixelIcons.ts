// 7x7 pixel icons for the dashboard (Slate Retro design), drawn at 2x. Each entry is an SVG
// path in a 7-unit grid (the logo uses 9). Status icons match the history patterns.
export const PIXEL_ICONS = {
  logo: "M0 0h9v2h-9zM0 2h1v6h-1zM8 2h1v5h-1zM2 3h1v1h-1zM4 3h3v1h-3zM2 5h1v1h-1zM4 5h2v1h-2zM7 6h1v1h-1zM6 7h2v1h-2zM0 8h7v1h-7z",
  search: "M1 0h3v1h-3zM0 1h1v3h-1zM4 1h1v3h-1zM1 4h4v1h-4zM4 5h2v1h-2zM5 6h2v1h-2z",
  plus: "M3 1h1v2h-1zM1 3h5v1h-5zM3 4h1v2h-1z",
  minimize: "M1 5h5v1h-5z",
  maximize: "M1 1h5v2h-5zM1 3h1v2h-1zM5 3h1v2h-1zM1 5h5v1h-5z",
  close: "M1 1h1v1h-1zM5 1h1v1h-1zM2 2h1v1h-1zM4 2h1v1h-1zM3 3h1v1h-1zM2 4h1v1h-1zM4 4h1v1h-1zM1 5h1v1h-1zM5 5h1v1h-1z",
  overview: "M5 1h1v5h-1zM3 3h1v3h-1zM1 4h1v2h-1zM0 6h7v1h-7z",
  schedule: "M0 0h7v1h-7zM0 1h1v6h-1zM6 1h1v6h-1zM0 6h7v1h-7zM2 2h3v1h-3zM2 4h2v1h-2z",
  tasks: "M0 1h1v1h-1zM2 1h5v1h-5zM0 3h1v1h-1zM2 3h5v1h-5zM0 5h1v1h-1zM2 5h5v1h-5z",
  notes: "M0 0h5v1h-5zM0 1h1v6h-1zM4 1h2v1h-2zM4 2h3v1h-3zM6 3h1v3h-1zM1 6h6v1h-6zM2 3h3v1h-3zM2 5h2v1h-2z",
  history: "M2 0h3v1h-3zM1 1h1v1h-1zM5 1h1v1h-1zM0 2h1v3h-1zM6 2h1v3h-1zM3 2h1v1h-1zM3 3h2v1h-2zM1 5h1v1h-1zM5 5h1v1h-1zM2 6h3v1h-3z",
  calendar: "M1 0h1v1h-1zM5 0h1v1h-1zM0 1h7v1h-7zM0 2h1v4h-1zM6 2h1v4h-1zM2 3h1v1h-1zM4 3h1v1h-1zM2 5h1v1h-1zM4 5h1v1h-1zM0 6h7v1h-7z",
  settings: "M2 0h1v1h-1zM4 0h1v1h-1zM1 1h5v1h-5zM0 2h2v1h-2zM5 2h2v1h-2zM1 3h1v1h-1zM5 3h1v1h-1zM0 4h2v1h-2zM5 4h2v1h-2zM1 5h5v1h-5zM2 6h1v1h-1zM4 6h1v1h-1z",
  completed: "M6 1h1v1h-1zM5 2h1v1h-1zM0 3h1v1h-1zM4 3h1v1h-1zM1 4h1v1h-1zM3 4h1v1h-1zM2 5h1v1h-1z",
  missed: "M1 1h1v1h-1zM5 1h1v1h-1zM2 2h1v1h-1zM4 2h1v1h-1zM3 3h1v1h-1zM2 4h1v1h-1zM4 4h1v1h-1zM1 5h1v1h-1zM5 5h1v1h-1z",
  skipped: "M0 1h1v1h-1zM3 1h1v1h-1zM1 2h1v1h-1zM4 2h1v1h-1zM2 3h1v1h-1zM5 3h1v1h-1zM1 4h1v1h-1zM4 4h1v1h-1zM0 5h1v1h-1zM3 5h1v1h-1z",
  delayed: "M0 0h7v1h-7zM1 1h1v1h-1zM5 1h1v1h-1zM2 2h1v1h-1zM4 2h1v1h-1zM3 3h1v1h-1zM2 4h1v1h-1zM4 4h1v1h-1zM1 5h5v1h-5zM0 6h7v1h-7z",
  open: "M2 0h3v1h-3zM1 1h1v1h-1zM5 1h1v1h-1zM0 2h1v3h-1zM6 2h1v3h-1zM1 5h1v1h-1zM5 5h1v1h-1zM2 6h3v1h-3z",
  overdue: "M3 0h1v4h-1zM3 5h1v1h-1z",
  chevronRight: "M2 1h1v1h-1zM3 2h1v1h-1zM4 3h1v1h-1zM3 4h1v1h-1zM2 5h1v1h-1z",
  chevronLeft: "M4 1h1v1h-1zM3 2h1v1h-1zM2 3h1v1h-1zM3 4h1v1h-1zM4 5h1v1h-1z",
  chevronDown: "M1 2h1v1h-1zM5 2h1v1h-1zM2 3h1v1h-1zM4 3h1v1h-1zM3 4h1v1h-1z",
  light: "M3 0h1v1h-1zM1 1h1v1h-1zM5 1h1v1h-1zM2 2h3v3h-3zM0 3h1v1h-1zM6 3h1v1h-1zM1 5h1v1h-1zM5 5h1v1h-1zM3 6h1v1h-1z",
  backlit: "M2 0h3v1h-3zM1 1h5v1h-5zM0 2h7v3h-7zM1 5h5v1h-5zM2 6h3v1h-3z",
  more: "M1 3h1v1h-1zM3 3h1v1h-1zM5 3h1v1h-1z",
} as const;

export type PixelIconName = keyof typeof PIXEL_ICONS;
