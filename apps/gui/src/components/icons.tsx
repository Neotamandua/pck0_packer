/** 16px line icons drawn with currentColor. */
const paths = {
  open: "M1.5 12.5v-9h4l1.5 1.5h5.5v2 M1.5 12.5l2-5.5h11l-2 5.5z",
  extract: "M8 2v8 M4.5 6.5 8 10l3.5-3.5 M2.5 11v2.5h11V11",
  test: "M8 1.5 13.5 4v4c0 3.2-2.4 5.6-5.5 6.5C4.9 13.6 2.5 11.2 2.5 8V4z M5.5 8l1.8 1.8L10.8 6.3",
  repack: "M13 6.5A5 5 0 0 0 4 4.4L2.5 6 M2.5 3v3h3 M3 9.5a5 5 0 0 0 9 2.1l1.5-1.6 M13.5 13v-3h-3",
  newArchive: "M4 1.5h5l3 3v10H4z M8 7v5 M5.5 9.5h5",
  folder: "M1.5 3.5h4.5l1.5 1.5h7v8h-13z",
  file: "M4 1.5h5l3 3v10H4z M9 1.5v3h3",
  script: "M4 1.5h5l3 3v10H4z M9 1.5v3h3 M6 10.5h4 M6 8.5h2.5",
  search: "M10.5 10.5 14 14 M11.5 7a4.5 4.5 0 1 1-9 0 4.5 4.5 0 0 1 9 0z",
  up: "M8 13V3 M4 7l4-4 4 4",
  chevron: "M6 3l5 5-5 5",
  check: "M3 8.5 6.5 12 13 4.5",
  warning: "M8 2 15 14H1z M8 6.5v3.5 M8 12v.5",
  error: "M8 1.8a6.2 6.2 0 1 1 0 12.4A6.2 6.2 0 0 1 8 1.8z M5.8 5.8l4.4 4.4 M10.2 5.8l-4.4 4.4",
  close: "M3.5 3.5l9 9 M12.5 3.5l-9 9",
  box: "M2 4.5 8 1.5l6 3v7l-6 3-6-3z M2 4.5l6 3 6-3 M8 7.5v7",
} as const;

export type IconName = keyof typeof paths;

export function Icon({ name, size = 16, className }: { name: IconName; size?: number; className?: string }) {
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 16 16"
      aria-hidden="true"
      focusable="false"
    >
      <path d={paths[name]} fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  );
}
