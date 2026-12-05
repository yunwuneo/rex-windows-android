import main from "../../src-tauri/capabilities/main.json";
import settings from "../../src-tauri/capabilities/settings.json";
import mainSettings from "../../src-tauri/capabilities/main-settings.json";
import player from "../../src-tauri/capabilities/player.json";
import { vi } from "vitest";
import type { Event, EventCallback, EventName } from "@tauri-apps/api/event";
import type { PlayerEvent } from "@/types/player";

type Command = (args: Record<string, unknown>) => unknown;
type Listener = EventCallback<unknown>;

const commands = new Map<string, Command>();
const listeners = new Map<EventName, Map<number, Listener>>();
type WindowLabel = "main" | "settings" | "player";
const capabilities = [main, settings, mainSettings, player];
let windowLabel: WindowLabel = "main";
let nextId = 0;
let playerChannel: MockChannel<PlayerEvent> | undefined;

export class MockChannel<T> {
  onmessage: (payload: T) => void = () => {};
}

export function emitPlayerEvent(event: PlayerEvent) {
  playerChannel?.onmessage(event);
}

export const invokeMock = vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
  const permission = "allow-" + command.replaceAll("_", "-");
  if (!capabilities.some((manifest) =>
    manifest.windows.includes(windowLabel) && manifest.permissions.includes(permission),
  )) {
    throw new Error("auth.forbiddenWindow: " + windowLabel + " cannot invoke " + command);
  }
  const handler = commands.get(command);
  if (!handler) throw new Error(`Unstubbed Tauri command: ${command}`);
  if (command === "player_attach" && args.onEvent instanceof MockChannel) playerChannel = args.onEvent;
  return handler(args);
});

export const listenMock = vi.fn(async (event: EventName, callback: Listener) => {
  const id = ++nextId;
  const group = listeners.get(event) ?? new Map<number, Listener>();
  listeners.set(event, group);
  group.set(id, callback);
  return () => { group.delete(id); };
});

export const emitToMock = vi.fn(async (target: string, event: EventName, payload?: unknown) => {
  if (target === windowLabel) emitEvent(event, payload);
});

export function stubCommand(command: string, handler: Command): void {
  commands.set(command, handler);
}

export function emitEvent<T>(event: EventName, payload: T): void {
  for (const [id, callback] of [...(listeners.get(event) ?? [])]) {
    const message: Event<T> = { event, id, payload };
    callback(message);
  }
}

export function enableTauri(label: WindowLabel = "main"): void {
  windowLabel = label;
  Object.defineProperty(window, "__TAURI_INTERNALS__", { configurable: true, value: {} });
}

export function resetTauriMock(): void {
  Reflect.deleteProperty(window, "__TAURI_INTERNALS__");
  windowLabel = "main";
  playerChannel = undefined;
  commands.clear();
  listeners.clear();
  invokeMock.mockClear();
  listenMock.mockClear();
  emitToMock.mockClear();
}
