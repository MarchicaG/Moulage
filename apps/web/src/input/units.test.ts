import { afterEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../i18n';
import { cmToMm, formatCm, mmToCm, sliderMaxCm, sliderMinCm, typedMeasure } from './units';

describe('body panel units', () => {
  afterEach(() => setLanguage('it'));

  it('converts between mm and cm', () => {
    expect(mmToCm(720)).toBe(72);
    expect(mmToCm(725)).toBe(72.5);
    expect(cmToMm(72.5)).toBe(725);
  });

  it('rounds to the 5 mm grid, without float noise', () => {
    expect(cmToMm(72.3)).toBe(725);
    expect(cmToMm(72.2)).toBe(720);
    expect(cmToMm(0.1 + 0.2)).toBe(5);
    expect(cmToMm(1234.5)).toBe(12345);
  });

  it('round trips every grid position', () => {
    for (let mm = 0; mm <= 2000; mm += 5) expect(cmToMm(mmToCm(mm))).toBe(mm);
  });

  it('formats with one decimal and an Italian comma', () => {
    expect(formatCm(720)).toBe('72,0 cm');
    expect(formatCm(725)).toBe('72,5 cm');
    expect(formatCm(1234)).toBe('123,4 cm');
  });

  it('formats with a point in English', () => {
    setLanguage('en');
    expect(formatCm(720)).toBe('72.0 cm');
    expect(formatCm(1234)).toBe('123.4 cm');
  });

  it('takes a measure typed with a comma or a point, to the millimetre', () => {
    for (const text of ['71,3', '71.3', ' 71,3 cm']) expect(typedMeasure(text, 521, 1099)).toEqual({ mm: 713, limit: null });
    for (const text of ['', 'vita', '7x', '1e3']) expect(typedMeasure(text, 521, 1099)).toBeNull();
  });

  it('brings a typed measure back to the ends of its slider and says which', () => {
    expect(typedMeasure('20', 521, 1099)).toEqual({ mm: 525, limit: 'min' });
    expect(typedMeasure('713', 521, 1099)).toEqual({ mm: 1095, limit: 'max' });
    expect(typedMeasure('-5', 521, 1099)).toEqual({ mm: 525, limit: 'min' });
    expect(typedMeasure('109,5', 521, 1099)).toEqual({ mm: 1095, limit: null });
  });

  it('keeps the slider range inside the accepted range', () => {
    expect(sliderMinCm(521)).toBe(52.5);
    expect(sliderMinCm(520)).toBe(52);
    expect(sliderMaxCm(1099)).toBe(109.5);
    expect(sliderMaxCm(1100)).toBe(110);
  });
});
