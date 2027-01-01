// The phone of the machine's check: opens the link of the QR code in a browser the size of a
// phone, fills in the form and sends it. PLAYWRIGHT_MODULE names Playwright; PHONE_BROWSER a
// Chrome, if it isn't the one that Playwright brings.
//
//     node phone.mjs LINK OUT_DIR
import { createRequire } from 'node:module';

const playwright = createRequire(import.meta.url)(process.env.PLAYWRIGHT_MODULE || 'playwright');
const [link, out] = process.argv.slice(2);
let bad = 0;
const check = (what, good, why) => {
    bad += good ? 0 : 1;
    console.log(`${good ? 'ok' : 'FAIL'}: phone: ${what}${good ? '' : `: ${why}`}`);
};

const browser = await playwright.chromium.launch({ executablePath: process.env.PHONE_BROWSER });
try {
    const phone = playwright.devices['Pixel 7'];
    // A phone warns about the certificate, and its user goes on.
    const strict = await (await browser.newContext(phone)).newPage();
    const warning = await strict.goto(link).then(() => '', error => error.message);
    check('the only complaint is the certificate', /ERR_CERT_AUTHORITY_INVALID/.test(warning), warning || 'none');

    const page = await (await browser.newContext({ ...phone, ignoreHTTPSErrors: true })).newPage();
    const error = page.locator('#form-error');
    await page.goto(link);
    await page.screenshot({ path: `${out}/phone-form.png` });
    const wide = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    check('the form fits the width', wide <= 0, `${wide} pixels too wide`);

    await page.fill('#fullname', 'Phone Person');
    await page.fill('#password', 'short');
    await page.fill('#password-confirm', 'short');
    await page.tap('button[type=submit]');
    const short = await error.textContent();
    check('a short password is refused in words', short.trim(), 'nothing is said');
    await page.fill('#password', 'correct horse');
    await page.fill('#password-confirm', 'correct house');
    await page.tap('button[type=submit]');
    const differ = await error.textContent();
    check('two that differ are refused in other words', differ.trim() && differ !== short, differ);
    await page.screenshot({ path: `${out}/phone-error.png` });
    await page.fill('#password-confirm', 'correct horse');
    await page.tap('button[type=submit]');
    const sent = await page.locator('#success-state').waitFor({ timeout: 15000 }).then(() => true, () => false);
    check('a good one is taken', sent, await error.textContent());
    await page.screenshot({ path: `${out}/phone-sent.png` });

    const again = await (await browser.newContext({ ...phone, ignoreHTTPSErrors: true })).newPage();
    const answer = await again.goto(link, { timeout: 15000 }).catch(() => null);
    check('the link works once', !answer || !answer.ok(), `it answers ${answer?.status()}`);
} finally {
    await browser.close();
}
process.exit(bad ? 1 : 0);
