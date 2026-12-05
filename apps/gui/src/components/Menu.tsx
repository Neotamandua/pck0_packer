import { useEffect, useRef, useState } from "react";
import type { KeyboardEvent, ReactNode } from "react";

export type MenuEntry =
  | { kind: "header"; label: string }
  | { kind: "separator" }
  | {
      kind?: "item";
      label: string;
      shortcut?: string;
      /** Radio or check state; undefined for a plain command. */
      checked?: boolean;
      disabled?: boolean;
      onSelect: () => void;
    };

export interface MenuSpec {
  label: string;
  items: MenuEntry[];
}

/** A button that opens a dropdown menu. `open` may be controlled by a menu bar. */
export function MenuButton({
  label,
  items,
  className = "menu-trigger",
  title,
  placement = "below",
  open: controlledOpen,
  onOpenChange,
  onHover,
}: {
  label: ReactNode;
  items: MenuEntry[];
  className?: string;
  title?: string;
  placement?: "below" | "above";
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  onHover?: () => void;
}) {
  const [localOpen, setLocalOpen] = useState(false);
  const open = controlledOpen ?? localOpen;
  const setOpen = (next: boolean) => {
    if (controlledOpen === undefined) setLocalOpen(next);
    onOpenChange?.(next);
  };
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const focusFirst = useRef(false);

  useEffect(() => {
    if (!open) return;
    const close = (event: MouseEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", escape);
    if (focusFirst.current) {
      focusFirst.current = false;
      root.current?.querySelector<HTMLButtonElement>("[role^=menuitem]:not(:disabled)")?.focus();
    }
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", escape);
    };
  });

  const itemKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const buttons = [
      ...(root.current?.querySelectorAll<HTMLButtonElement>("[role^=menuitem]:not(:disabled)") ?? []),
    ];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      buttons[(at + step + buttons.length) % buttons.length]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      trigger.current?.focus();
    } else if (event.key === "Tab") {
      setOpen(false);
    }
  };

  return (
    <div className="menu-root" ref={root} onMouseEnter={onHover}>
      <button
        ref={trigger}
        type="button"
        className={className}
        title={title}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            focusFirst.current = true;
            setOpen(true);
          }
        }}
      >
        {label}
      </button>
      {open && (
        <div className={`menu-popup ${placement}`} role="menu" onKeyDown={itemKeyDown}>
          {items.map((item, i) => {
            if (item.kind === "separator") return <div key={i} className="menu-separator" role="separator" />;
            if (item.kind === "header") {
              return (
                <div key={i} className="menu-header" role="presentation">
                  {item.label}
                </div>
              );
            }
            return (
              <button
                key={i}
                type="button"
                role={item.checked === undefined ? "menuitem" : "menuitemradio"}
                aria-checked={item.checked}
                disabled={item.disabled}
                onClick={() => {
                  setOpen(false);
                  item.onSelect();
                }}
              >
                <span className="menu-check" aria-hidden="true">
                  {item.checked ? "✓" : ""}
                </span>
                <span className="menu-label">{item.label}</span>
                {item.shortcut && <kbd>{item.shortcut}</kbd>}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

/** The window's menu bar: once a menu is open, hovering another opens it instead. */
export function MenuBar({ menus, label }: { menus: MenuSpec[]; label: string }) {
  const [open, setOpen] = useState<number | null>(null);
  return (
    <nav className="menu-bar" aria-label={label}>
      {menus.map((menu, i) => (
        <MenuButton
          key={menu.label}
          label={menu.label}
          items={menu.items}
          open={open === i}
          onOpenChange={(next) => setOpen(next ? i : null)}
          onHover={() => {
            if (open !== null && open !== i) setOpen(i);
          }}
        />
      ))}
    </nav>
  );
}
