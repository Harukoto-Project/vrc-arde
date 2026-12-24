const TEXT_LIMITS = { vrchat: 64, x: 64, environment: 64, voice: 64, language: 64, friend: 64, avatar: 64, likes: 120, dislikes: 120 } as const;
const CHOICES = { palette: ["cyan", "coral", "mint", "lilac"], mode: ["light", "dark"], side: ["left", "right"] } as const;

type Hours = { start: number; end: number } | null;

export type Card = { name: string; message: string; links: string[]; weekday: Hours; holiday: Hours } & Record<keyof typeof TEXT_LIMITS, string> & {
    [K in keyof typeof CHOICES]: (typeof CHOICES)[K][number];
  };

const DEFAULTS = {
  name: "",
  message: "",
  links: [],
  weekday: null,
  holiday: null,
  ...Object.fromEntries(Object.keys(TEXT_LIMITS).map((key) => [key, ""])),
  ...Object.fromEntries(Object.entries(CHOICES).map(([key, values]) => [key, values[0]])),
} as unknown as Card;

export function readCard(data: string): Card {
  return { ...DEFAULTS, ...(JSON.parse(data) as Partial<Card>) };
}

export function isText(value: unknown, max: number): value is string {
  return typeof value === "string" && value.length <= max && !/\p{Cc}/u.test(value);
}

function isHour(value: unknown): value is number {
  return Number.isInteger(value) && (value as number) >= 0 && (value as number) <= 23;
}

function parseHours(value: unknown): Hours | undefined {
  if (value === null) return null;
  const { start, end } = (value ?? {}) as Record<string, unknown>;
  return isHour(start) && isHour(end) ? { start, end } : undefined;
}

export function parseCard(body: unknown) {
  if (typeof body !== "object" || body === null) return null;
  const input = body as Record<string, unknown>;
  const { id, name, message = "", links = [] } = input;
  if (typeof id !== "string" || !/^[a-z0-9_-]{3,32}$/.test(id)) return null;
  if (!isText(name, 64) || name.trim() === "" || !isText(message, 200)) return null;
  if (!Array.isArray(links) || links.length > 5) return null;
  if (!links.every((link): link is string => isText(link, 200) && link.startsWith("https://"))) return null;

  const weekday = parseHours(input.weekday ?? null);
  const holiday = parseHours(input.holiday ?? null);
  if (weekday === undefined || holiday === undefined) return null;

  const texts = Object.entries(TEXT_LIMITS).map(([key, max]) => [key, input[key] === undefined ? "" : input[key], max] as const);
  if (!texts.every(([, value, max]) => isText(value, max))) return null;
  const choices = Object.entries(CHOICES).map(([key, values]) => [key, input[key] === undefined ? values[0] : input[key], values] as const);
  if (!choices.every(([, value, values]) => (values as readonly unknown[]).includes(value))) return null;

  const extras = Object.fromEntries([...texts, ...choices].map(([key, value]) => [key, value]));
  return { id, card: { name, message, links, weekday, holiday, ...extras } as Card };
}
