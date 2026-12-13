// Windows integration test. Only synthetic pages in temporary browser profiles.
// Route all requests locally and run the Rust reader restricted to fixture titles.
const { chromium } = require("playwright-core");
const { execFileSync } = require("node:child_process");

async function run() {
  const test = ["test", "--locked", "-q", "-p", "roomleft"];
  execFileSync("cargo", [...test, "--no-run"], {stdio:"inherit"});
  const browsers = [];
  const billing = "https://platform.claude.com/spending/billing";
  const credits = "<h2>Credit balance</h2><div>US$0.00</div><div>US$12.34 promotional credit available</div>";
  const usage = "https://claude.ai/settings/usage";
  const resets = "<h2>Limit resets</h2><div>Full reset</div><div>Expires 23 Oct</div>" +
    "<button disabled><span>Reset for free</span></button><div>5-hour reset</div><div>None right now</div>";
  const makeWindow = async () => {
    const browser = await chromium.launch({executablePath:process.env.CHROME_PATH, headless:false,
      args:["--window-size=700,500"]});
    browsers.push(browser);
    const page = await browser.newPage({viewport:null});
    let html;
    await page.route("**/*", request => request.request().isNavigationRequest()
      ? request.fulfill({contentType:"text/html", body:html}) : request.abort());
    return async (url, body) => {
      html = "<title>Room Left Billing Fixture " + browsers.length + "</title>" + body;
      // Re-entering the same hash route can keep the previous document alive.
      if (page.url() === url) await page.goto("about:blank");
      await page.goto(url);
      await page.bringToFront();
    };
  };
  const check = name => {
    console.log("Checking", name);
    execFileSync("cargo", [...test, "console::reader::tests::browser_fixture", "--", "--ignored", "--exact"],
      {env:{...process.env, ROOMLEFT_FIXTURE:name}, stdio:"inherit", timeout:30000});
  };
  try {
    const show = await makeWindow();
    await show(billing, credits + "<div>When credit balance reaches</div><div>US$40.00</div>");
    check("visible");
    await show(billing + "/other", credits);
    check("unrelated");
    await show(billing, "<h1>Billing</h1><div style='height:5000px'></div>" + credits);
    check("offscreen");
    await show(billing, "<h1>Billing</h1><iframe srcdoc='" + credits + "'></iframe>");
    check("frame");
    await show(usage + "/?panel=limits#resets", resets);
    check("resets");
    await show(usage, resets.replace("<button disabled><span>Reset for free</span></button>",
      '<button aria-label="Reset for free"></button>'));
    check("resets");
    await show(usage + "/other", resets);
    check("resets-unrelated");
    await show(billing, resets);
    check("resets-unrelated");
    await show(usage, "<h1>Usage</h1><div style='height:5000px'></div>" + resets);
    check("resets-offscreen");
    await show(usage, "<h1>Usage</h1><iframe srcdoc='" + resets + "'></iframe>");
    check("resets-frame");
    const modal = "https://claude.ai/new#settings/usage";
    const panel = '<div role="dialog" aria-modal="true" aria-label="Settings"><h2>Limit resets</h2>' +
      '<span>2 available</span><div>Weekly reset</div><div>Expires Apr&nbsp;17, 11:59&nbsp;AM&nbsp;GMT+7</div>' +
      '<button aria-label="Reset for free Weekly reset">Reset for free</button>' +
      '<div>Fable reset</div><div>Expires Jun 13, 2032, 2:59 PM GMT+7</div>' +
      '<button aria-label="Reset for free Fable reset">Reset for free</button></div>';
    await show(modal, resets + panel);
    check("resets-dialog");
    await show(modal, resets);
    check("resets-unrelated");
    await show(modal, panel.replace('aria-label="Settings"', 'aria-label="Example"'));
    check("resets-unrelated");
    await show(billing, credits);
    const second = await makeWindow();
    await second("https://platform.claude.com/settings/billing", credits);
    check("multiple");
    await show(usage, resets);
    await second(usage, resets);
    check("resets-multiple");
  } finally {
    await Promise.all(browsers.map(browser => browser.close()));
  }
}
run().catch(error => { console.error(error.message); process.exitCode = 1; });
