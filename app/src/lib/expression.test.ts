import { describe, expect, it } from 'vitest';
import {
  evaluateExpression,
  evaluateValue,
  formatExprNumber,
  looksLikeExpression,
  resolveValues,
} from './expression';

const noRefs = () => '{missing}';

describe('expression evaluator', () => {
  it('evaluates arithmetic with precedence and parentheses', () => {
    expect(evaluateExpression('1 + 2 * 3', noRefs)).toBe(7);
    expect(evaluateExpression('(1 + 2) * 3', noRefs)).toBe(9);
    expect(evaluateExpression('10 / 4', noRefs)).toBe(2.5);
    expect(evaluateExpression('-2 * -3', noRefs)).toBe(6);
    expect(evaluateExpression('2 - 3 - 4', noRefs)).toBe(-5);
  });

  it('reads {key} references through the lookup', () => {
    const lookup = (key: string) => ({ price: '10', name: 'acme' })[key] ?? `{${key}}`;
    expect(evaluateExpression('{price} * 1.05', lookup)).toBe(10.5);
    expect(evaluateExpression('upper({name})', lookup)).toBe('ACME');
    // Unknown references stay literal; arithmetic on them is a clear error.
    expect(evaluateExpression('{missing}', lookup)).toBe('{missing}');
    expect(evaluateExpression('{missing} + 1', lookup)).toBe('{missing}1');
    expect(() => evaluateExpression('{missing} * 2', lookup)).toThrow(/not a number/);
  });

  it('supports string literals, concatenation and escapes', () => {
    expect(evaluateExpression("'a' + 'b'", noRefs)).toBe('ab');
    expect(evaluateExpression('"x" + 1', noRefs)).toBe('x1');
    expect(evaluateExpression("'it\\'s'", noRefs)).toBe("it's");
    expect(() => evaluateExpression("'a' - 1", noRefs)).toThrow(/not a number/);
  });

  it('whitelists the functions and checks their arity', () => {
    expect(evaluateExpression('upper("ab")', noRefs)).toBe('AB');
    expect(evaluateExpression('lower("AB")', noRefs)).toBe('ab');
    expect(evaluateExpression('round(2.5)', noRefs)).toBe(3);
    expect(evaluateExpression('round(-2.5)', noRefs)).toBe(-3);
    expect(evaluateExpression('fixed(1/3)', noRefs)).toBe('0.33');
    expect(evaluateExpression('fixed(1/3, 4)', noRefs)).toBe('0.3333');
    expect(() => evaluateExpression('round()', noRefs)).toThrow(/takes 1 argument/);
    expect(() => evaluateExpression('fixed(1, 2, 3)', noRefs)).toThrow(/takes 1-2/);
    expect(() => evaluateExpression('upper(1, 2)', noRefs)).toThrow(/takes 1 argument/);
  });

  it('rejects anything outside the whitelist', () => {
    expect(() => evaluateExpression('constructor(1)', noRefs)).toThrow(/unknown function/);
    expect(() => evaluateExpression('process', noRefs)).toThrow(/unknown name/);
    expect(() => evaluateExpression('1; 2', noRefs)).toThrow(/unexpected/);
    expect(() => evaluateExpression('(1 + 2', noRefs)).toThrow(/closing parenthesis/);
    expect(() => evaluateExpression('{unclosed', noRefs)).toThrow(/unclosed reference/);
    expect(() => evaluateExpression('"open', noRefs)).toThrow(/unterminated string/);
    expect(() => evaluateExpression('1 / 0', noRefs)).toThrow(/division by zero/);
    expect(() => evaluateExpression('', noRefs)).toThrow(/empty expression/);
    expect(() => evaluateExpression('1 $ 2', noRefs)).toThrow(/unexpected character/);
  });

  it('formats numbers without float noise', () => {
    expect(formatExprNumber(3)).toBe('3');
    expect(formatExprNumber(10.5)).toBe('10.5');
    expect(formatExprNumber(0.1 + 0.2)).toBe('0.3');
    expect(() => formatExprNumber(Number.NaN)).toThrow(/finite/);
  });

  it('decides when a value looks like an expression', () => {
    expect(looksLikeExpression('{price} * 1.05')).toBe(true);
    expect(looksLikeExpression('upper({name})')).toBe(true);
    expect(looksLikeExpression('round(3.6)')).toBe(true);
    expect(looksLikeExpression('plain text')).toBe(false);
    expect(looksLikeExpression('Hello {name}')).toBe(true);
    expect(looksLikeExpression('10-20')).toBe(false);
  });

  it('evaluates values explicitly with = and opportunistically without it', () => {
    const lookup = (key: string) => ({ price: '10' })[key] ?? `{${key}}`;
    // Explicit: errors are reported.
    expect(evaluateValue('= {price} * 2', lookup)).toEqual({
      text: '20',
      expression: true,
      error: null,
    });
    expect(evaluateValue('= price *', lookup).error).toMatch(/unknown name/);
    expect(evaluateValue('=', lookup).error).toMatch(/empty expression/);
    // Implicit: only when it looks like one, and failures stay literal.
    expect(evaluateValue('{price} * 2', lookup).text).toBe('20');
    expect(evaluateValue('Hello {name}', lookup)).toEqual({
      text: 'Hello {name}',
      expression: false,
      error: null,
    });
    expect(evaluateValue('10-20', lookup)).toEqual({
      text: '10-20',
      expression: false,
      error: null,
    });
  });

  it('resolves values that reference each other and reports cycles', () => {
    const { resolved, errors } = resolveValues({
      price: '10',
      tax: '{price} * 0.2',
      total: '{price} + {tax}',
      upper: 'upper({total})',
    });
    expect(resolved.price).toBe('10');
    expect(resolved.tax).toBe('2');
    expect(resolved.total).toBe('12');
    expect(resolved.upper).toBe('12');
    expect(errors).toEqual({});

    const cycle = resolveValues({ a: '{b}', b: '{a}' });
    expect(cycle.errors.a).toBe('circular reference');
    expect(cycle.resolved.a).toBe('{a}');

    const bad = resolveValues({ broken: '= 1 +' });
    expect(bad.errors.broken).toMatch(/unexpected end/);
    expect(bad.resolved.broken).toBe('= 1 +');
  });
});
