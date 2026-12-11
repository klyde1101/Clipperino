import test from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_SHORTCUTS,
  eventToShortcut,
  hasPrimaryModifier,
  isEditableTarget,
  matchesShortcut,
} from "./shortcuts.ts";

function fakeKeyEvent(
  overrides: Partial<
    Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">
  >
): KeyboardEvent {
  return {
    key: "",
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    ...overrides,
  } as KeyboardEvent;
}

test("eventToShortcut normalizes modifier combinations and ignores bare modifiers", () => {
  assert.equal(eventToShortcut(fakeKeyEvent({ key: "Control", ctrlKey: true })), null);
  assert.equal(eventToShortcut(fakeKeyEvent({ key: "Shift", shiftKey: true })), null);
  assert.equal(
    eventToShortcut(fakeKeyEvent({ key: "t", ctrlKey: true, shiftKey: true })),
    "Ctrl+Shift+T"
  );
  assert.equal(
    eventToShortcut(fakeKeyEvent({ key: " ", ctrlKey: true })),
    "Ctrl+Space"
  );
  assert.equal(
    eventToShortcut(fakeKeyEvent({ key: "Enter", metaKey: true })),
    "Ctrl+Enter"
  );
});

test("matchesShortcut matches case-insensitively against defaults", () => {
  assert.equal(
    matchesShortcut(
      fakeKeyEvent({ key: ",", ctrlKey: true }),
      DEFAULT_SHORTCUTS.openSettings
    ),
    true
  );
  assert.equal(
    matchesShortcut(
      fakeKeyEvent({ key: "l", ctrlKey: true }),
      DEFAULT_SHORTCUTS.focusUrl
    ),
    true
  );
  assert.equal(
    matchesShortcut(fakeKeyEvent({ key: "l" }), DEFAULT_SHORTCUTS.focusUrl),
    false
  );
});

test("hasPrimaryModifier and isEditableTarget guard text inputs from single-key bindings", () => {
  assert.equal(hasPrimaryModifier("Ctrl+L"), true);
  assert.equal(hasPrimaryModifier("Alt+S"), true);
  assert.equal(hasPrimaryModifier("Shift+T"), false);
  assert.equal(hasPrimaryModifier("K"), false);

  assert.equal(
    isEditableTarget({ tagName: "INPUT" } as unknown as EventTarget),
    true
  );
  assert.equal(
    isEditableTarget({ tagName: "TEXTAREA" } as unknown as EventTarget),
    true
  );
  assert.equal(
    isEditableTarget({ tagName: "DIV", isContentEditable: true } as unknown as EventTarget),
    true
  );
  assert.equal(
    isEditableTarget({ tagName: "BUTTON" } as unknown as EventTarget),
    false
  );
  assert.equal(isEditableTarget(null), false);
});
