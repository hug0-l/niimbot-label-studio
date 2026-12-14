/**
 * Tiny safe expression evaluator for value entries.
 *
 * Grammar (whitelist only, no `eval`):
 *
 * ```text
 * expr    := term (('+' | '-') term)*
 * term    := unary (('*' | '/') unary)*
 * unary   := ('-' | '+')? primary
 * primary := number | string | '{key}' | ident '(' args ')' | '(' expr ')'
 * args    := expr (',' expr)*
 * ```
 *
 * `{key}` reads another value entry (resolved lazily, so values can reference
 * each other), strings are single or double quoted, and the only functions are
 * `upper`, `lower`, `round` and `fixed`. `+` concatenates when either side is a
 * string and adds otherwise; `- * /` require numeric operands.
 */

/** Expression result: a number, or a string from concatenation/functions. */
export type ExprValue = number | string;

/** A parse or evaluation failure, always safe to show to the user. */
export class ExpressionError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ExpressionError';
  }
}

type TokenKind = 'number' | 'string' | 'ref' | 'name' | 'op' | 'lparen' | 'rparen' | 'comma';

interface Token {
  kind: TokenKind;
  /** Raw source text (for error messages). */
  text: string;
  /** Parsed payload: the number, the string contents, or the reference key. */
  value?: string;
}

const REF_KEY = /^[A-Za-z0-9_.-]+$/;

function tokenize(source: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  while (i < source.length) {
    const ch = source[i];
    if (ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r') {
      i += 1;
      continue;
    }
    if (ch === '(') {
      tokens.push({ kind: 'lparen', text: ch });
      i += 1;
      continue;
    }
    if (ch === ')') {
      tokens.push({ kind: 'rparen', text: ch });
      i += 1;
      continue;
    }
    if (ch === ',') {
      tokens.push({ kind: 'comma', text: ch });
      i += 1;
      continue;
    }
    if (ch === '+' || ch === '-' || ch === '*' || ch === '/') {
      tokens.push({ kind: 'op', text: ch });
      i += 1;
      continue;
    }
    if (ch === '{') {
      const close = source.indexOf('}', i + 1);
      if (close < 0) throw new ExpressionError(`unclosed reference at ${i + 1}`);
      const key = source.slice(i + 1, close).trim();
      if (!REF_KEY.test(key)) {
        throw new ExpressionError(`invalid reference {${key}}`);
      }
      tokens.push({ kind: 'ref', text: `{${key}}`, value: key });
      i = close + 1;
      continue;
    }
    if (ch === '"' || ch === "'") {
      const quote = ch;
      let value = '';
      let j = i + 1;
      while (j < source.length && source[j] !== quote) {
        if (source[j] === '\\' && j + 1 < source.length) {
          value += source[j + 1];
          j += 2;
        } else {
          value += source[j];
          j += 1;
        }
      }
      if (j >= source.length) throw new ExpressionError(`unterminated string at ${i + 1}`);
      tokens.push({ kind: 'string', text: source.slice(i, j + 1), value });
      i = j + 1;
      continue;
    }
    const number = /^(?:\d+(?:\.\d*)?|\.\d+)/.exec(source.slice(i));
    if (number) {
      tokens.push({ kind: 'number', text: number[0], value: number[0] });
      i += number[0].length;
      continue;
    }
    const name = /^[A-Za-z_][A-Za-z0-9_]*/.exec(source.slice(i));
    if (name) {
      tokens.push({ kind: 'name', text: name[0], value: name[0] });
      i += name[0].length;
      continue;
    }
    throw new ExpressionError(`unexpected character ${JSON.stringify(ch)} at ${i + 1}`);
  }
  return tokens;
}

type Node =
  | { kind: 'number'; value: number }
  | { kind: 'string'; value: string }
  | { kind: 'ref'; key: string }
  | { kind: 'unary'; op: '-' | '+'; operand: Node }
  | { kind: 'binary'; op: '+' | '-' | '*' | '/'; left: Node; right: Node }
  | { kind: 'call'; name: string; args: Node[] };

class Parser {
  private index = 0;

  constructor(
    private readonly tokens: Token[],
    private readonly source: string,
  ) {}

  parse(): Node {
    const node = this.expression();
    const rest = this.peek();
    if (rest) throw new ExpressionError(`unexpected ${JSON.stringify(rest.text)}`);
    return node;
  }

  private peek(): Token | undefined {
    return this.tokens[this.index];
  }

  private next(): Token {
    const token = this.tokens[this.index];
    if (!token) throw new ExpressionError('unexpected end of expression');
    this.index += 1;
    return token;
  }

  private expression(): Node {
    let left = this.term();
    for (;;) {
      const token = this.peek();
      if (!token || token.kind !== 'op' || (token.text !== '+' && token.text !== '-')) return left;
      this.index += 1;
      left = { kind: 'binary', op: token.text, left, right: this.term() };
    }
  }

  private term(): Node {
    let left = this.unary();
    for (;;) {
      const token = this.peek();
      if (!token || token.kind !== 'op' || (token.text !== '*' && token.text !== '/')) return left;
      this.index += 1;
      left = { kind: 'binary', op: token.text, left, right: this.unary() };
    }
  }

  private unary(): Node {
    const token = this.peek();
    if (token && token.kind === 'op' && (token.text === '-' || token.text === '+')) {
      this.index += 1;
      return { kind: 'unary', op: token.text, operand: this.unary() };
    }
    return this.primary();
  }

  private primary(): Node {
    const token = this.next();
    switch (token.kind) {
      case 'number':
        return { kind: 'number', value: Number(token.value) };
      case 'string':
        return { kind: 'string', value: token.value ?? '' };
      case 'ref':
        return { kind: 'ref', key: token.value ?? '' };
      case 'lparen': {
        const node = this.expression();
        const close = this.peek();
        if (!close || close.kind !== 'rparen') throw new ExpressionError('missing closing parenthesis');
        this.index += 1;
        return node;
      }
      case 'name': {
        const open = this.peek();
        if (!open || open.kind !== 'lparen') {
          throw new ExpressionError(`unknown name ${JSON.stringify(token.text)}`);
        }
        this.index += 1;
        const args: Node[] = [];
        if (this.peek()?.kind !== 'rparen') {
          for (;;) {
            args.push(this.expression());
            if (this.peek()?.kind === 'comma') {
              this.index += 1;
              continue;
            }
            break;
          }
        }
        const close = this.next();
        if (close.kind !== 'rparen') throw new ExpressionError('missing closing parenthesis');
        return { kind: 'call', name: token.text.toLowerCase(), args };
      }
      default:
        throw new ExpressionError(`unexpected ${JSON.stringify(token.text)} in ${this.source}`);
    }
  }
}

/** A reference to a value that does not exist: kept visible as `{key}`. */
function missingKey(key: string): string {
  return `{${key}}`;
}

function toNumber(value: ExprValue): number {
  if (typeof value === 'number') return value;
  const n = Number(value.trim());
  if (!Number.isFinite(n)) {
    throw new ExpressionError(`${JSON.stringify(value)} is not a number`);
  }
  return n;
}

/** Stable number formatting: integers plain, decimals without trailing zeros. */
export function formatExprNumber(value: number): string {
  if (!Number.isFinite(value)) throw new ExpressionError('result is not a finite number');
  if (Number.isInteger(value)) return String(value);
  return String(Number(value.toFixed(6)));
}

function stringify(value: ExprValue): string {
  return typeof value === 'number' ? formatExprNumber(value) : value;
}

const FUNCTIONS: Record<string, { min: number; max: number; apply: (args: ExprValue[]) => ExprValue }> =
  {
    upper: { min: 1, max: 1, apply: ([value]) => stringify(value).toUpperCase() },
    lower: { min: 1, max: 1, apply: ([value]) => stringify(value).toLowerCase() },
    round: {
      min: 1,
      max: 1,
      // Half away from zero, so -1.5 -> -2 in both directions.
      apply: ([value]) => {
        const n = toNumber(value);
        return n < 0 ? -Math.round(-n) : Math.round(n);
      },
    },
    fixed: {
      min: 1,
      max: 2,
      apply: (args) => {
        const n = toNumber(args[0]);
        const digits = args.length > 1 ? Math.trunc(toNumber(args[1])) : 2;
        if (digits < 0 || digits > 20) throw new ExpressionError('fixed digits must be 0-20');
        return n.toFixed(digits);
      },
    },
  };

function evaluate(node: Node, lookup: (key: string) => string): ExprValue {
  switch (node.kind) {
    case 'number':
      return node.value;
    case 'string':
      return node.value;
    case 'ref':
      return lookup(node.key);
    case 'unary': {
      const value = evaluate(node.operand, lookup);
      const n = toNumber(value);
      return node.op === '-' ? -n : n;
    }
    case 'binary': {
      const left = evaluate(node.left, lookup);
      const right = evaluate(node.right, lookup);
      if (node.op === '+') {
        // Numeric when both sides look numeric ("10" + "2" = 12), otherwise
        // concatenate so text values and literals still combine ("a" + 1 = "a1").
        const a = typeof left === 'number' ? left : Number(left.trim());
        const b = typeof right === 'number' ? right : Number(right.trim());
        if (left !== '' && right !== '' && Number.isFinite(a) && Number.isFinite(b)) {
          return a + b;
        }
        return stringify(left) + stringify(right);
      }
      const a = toNumber(left);
      const b = toNumber(right);
      if (node.op === '-') return a - b;
      if (node.op === '*') return a * b;
      if (b === 0) throw new ExpressionError('division by zero');
      return a / b;
    }
    case 'call': {
      const fn = Object.prototype.hasOwnProperty.call(FUNCTIONS, node.name)
        ? FUNCTIONS[node.name]
        : undefined;
      if (!fn) throw new ExpressionError(`unknown function ${node.name}()`);
      if (node.args.length < fn.min || node.args.length > fn.max) {
        throw new ExpressionError(
          `${node.name}() takes ${fn.min === fn.max ? fn.min : `${fn.min}-${fn.max}`} argument(s)`,
        );
      }
      return fn.apply(node.args.map((arg) => evaluate(arg, lookup)));
    }
  }
}

/**
 * Evaluate one expression. `lookup` resolves `{key}` references (unknown keys
 * may stay literal, the caller decides).
 */
export function evaluateExpression(source: string, lookup: (key: string) => string): ExprValue {
  const tokens = tokenize(source);
  if (tokens.length === 0) throw new ExpressionError('empty expression');
  return evaluate(new Parser(tokens, source).parse(), lookup);
}

/** Whether a value should be tried as an expression without an `=` prefix. */
export function looksLikeExpression(value: string): boolean {
  const source = value.trim();
  if (!source) return false;
  // References are the common case ({price} * 1.05, upper({name})).
  if (/\{[A-Za-z0-9_.-]+\}/.test(source)) return true;
  // Explicit function calls are expressions too (round(3.6), fixed(1/3, 2)).
  return /^(upper|lower|round|fixed)\s*\(/i.test(source);
}

/** One value entry after evaluation. */
export interface ValueEvaluation {
  /** Text shown for this entry (the raw text when it is not an expression). */
  text: string;
  /** Whether the entry was treated as an expression. */
  expression: boolean;
  /** Parse/evaluation error, only reported for expressions. */
  error: string | null;
}

/**
 * Evaluate one value entry against other values.
 *
 * A leading `=` always means an expression and surfaces errors. Without it, a
 * value is only tried when it looks like one ([`looksLikeExpression`]) and a
 * failure falls back to the literal text.
 */
export function evaluateValue(
  raw: string,
  lookup: (key: string) => string,
): ValueEvaluation {
  const source = raw.trim();
  const explicit = source.startsWith('=');
  const body = explicit ? source.slice(1).trim() : source;
  if (!body) {
    return { text: raw, expression: explicit, error: explicit ? 'empty expression' : null };
  }
  if (!explicit && !looksLikeExpression(body)) {
    return { text: raw, expression: false, error: null };
  }
  try {
    return { text: stringify(evaluateExpression(body, lookup)), expression: true, error: null };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    return { text: raw, expression: explicit, error: explicit ? message : null };
  }
}

/** Values with expressions evaluated, plus the error per failing entry. */
export interface ResolvedValues {
  resolved: Record<string, string>;
  errors: Record<string, string>;
}

/**
 * Resolve every value entry, following references between entries.
 *
 * Entries are evaluated lazily and memoized; a reference cycle is reported on
 * the entry that closes it and left literal instead of recursing forever.
 */
export function resolveValues(values: Record<string, string>): ResolvedValues {
  const resolved: Record<string, string> = {};
  const errors: Record<string, string> = {};
  const stack: string[] = [];

  const resolveKey = (key: string): string => {
    if (Object.prototype.hasOwnProperty.call(resolved, key)) return resolved[key];
    const raw = values[key];
    if (raw === undefined) return missingKey(key);
    if (stack.includes(key)) {
      errors[key] = 'circular reference';
      return missingKey(key);
    }
    stack.push(key);
    const result = evaluateValue(raw, resolveKey);
    stack.pop();
    resolved[key] = result.text;
    if (result.error) errors[key] = result.error;
    return result.text;
  };

  for (const key of Object.keys(values)) resolveKey(key);
  return { resolved, errors };
}
