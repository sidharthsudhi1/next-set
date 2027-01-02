import { test, expect, open, settings, setUnits, stored } from './helpers.js';

test('units: chosen in Settings and kept', async ({ page }) => {
  await open(page);
  await settings(page);
  const units = page.getByRole('dialog', { name: 'Settings' }).getByRole('group', { name: 'Units' });
  const kg = units.getByRole('button', { name: 'kg, cm' });
  const lb = units.getByRole('button', { name: 'lb, in' });
  await expect(kg).toHaveAttribute('aria-pressed', 'true');
  await expect(lb).toHaveAttribute('aria-pressed', 'false');

  await setUnits(page, 'lb, in');
  await expect(kg).toHaveAttribute('aria-pressed', 'false');
  await expect.poll(async () => (await stored(page)).settings.units).toBe('Imperial');

  await page.reload();
  await settings(page);
  await expect(lb).toHaveAttribute('aria-pressed', 'true');

  await setUnits(page, 'kg, cm');
  await expect.poll(async () => 'units' in (await stored(page)).settings).toBe(false);
});
