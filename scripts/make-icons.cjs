// Regenerate the Windows assets from the same Tide artwork the flyout displays.
// Run on Windows with the Chromium and playwright-core used by test-ui.cjs.
const fs = require("node:fs");
const path = require("node:path");
const { chromium } = require("playwright-core");
const app = path.join(__dirname, "../app");
const tide = fs.readFileSync(path.join(app, "ui/logos/tide.svg"), "utf8").trim();
const write = (file, data) => fs.writeFileSync(path.join(app, "src-tauri/icons", file), data);

// NSIS shows the wide header on step pages and the tall panel on welcome/finish.
const mark = tide.replace(/^<svg[^>]*>/, "").replace(/<\/svg>$/, "");
const type = 'font-family="Segoe UI,Arial,sans-serif" font-weight="650"';
const header = `<rect width="150" height="57" fill="white"/>
  <g transform="translate(13 12) scale(.33)">${mark}</g>
  <text x="55" y="35" ${type} font-size="17.2" letter-spacing="-.6" fill="#152025">Room Left</text>`;
const waves = Array.from({length: 11}, (_, i) =>
  `<path d="M-22 ${222+9*i} C42 ${287+9*i} 87 ${149+12*i} 193 ${196+13*i}"/>`).join("");
const sidebar = `<defs>
  <linearGradient id="panel" x1=".35" y1="0" x2=".8" y2="1">
    <stop stop-color="#102933"/><stop offset=".5" stop-color="#09232d"/><stop offset="1" stop-color="#0a4d52"/>
  </linearGradient>
  <filter id="shadow" x="-50%" y="-50%" width="200%" height="220%" color-interpolation-filters="sRGB">
    <feDropShadow dx="0" dy="5" stdDeviation="5" flood-color="#000813" flood-opacity=".26"/>
  </filter></defs>
  <rect width="164" height="314" fill="url(#panel)"/>
  <g fill="none" stroke="#a4fbe2" stroke-width="1.1" opacity=".36">${waves}</g>
  <g transform="translate(44 48) scale(.76)" filter="url(#shadow)">${mark}</g>
  <text x="82" y="159" ${type} font-size="22" letter-spacing="-.8" fill="#fff" text-anchor="middle">Room Left</text>`;

// Windows ICO directory followed by one transparent PNG per display size.
function ico(frames) {
  const directory = Buffer.alloc(6 + frames.length * 16);
  directory.writeUInt16LE(1, 2);
  directory.writeUInt16LE(frames.length, 4);
  let offset = directory.length;
  frames.forEach((png, i) => {
    const pos = 6 + i * 16;
    directory[pos] = directory[pos+1] = png.readUInt32BE(16) % 256;
    directory.writeUInt16LE(1, pos+4);
    directory.writeUInt16LE(32, pos+6);
    directory.writeUInt32LE(png.length, pos+8);
    directory.writeUInt32LE(offset, pos+12);
    offset += png.length;
  });
  return Buffer.concat([directory, ...frames]);
}

// NSIS needs opaque 24-bit BGR, bottom row first, padded to four-byte rows.
function bitmap(rgba, width, height) {
  const stride = (width * 3 + 3) & ~3;
  const data = Buffer.alloc(54 + height * stride);
  data.write("BM");
  data.writeUInt32LE(data.length, 2);
  data.writeUInt32LE(54, 10);
  data.writeUInt32LE(40, 14);
  data.writeUInt32LE(width, 18);
  data.writeUInt32LE(height, 22);
  data.writeUInt16LE(1, 26);
  data.writeUInt16LE(24, 28);
  data.writeUInt32LE(height * stride, 34);
  data.writeUInt32LE(3780, 38);
  data.writeUInt32LE(3780, 42);
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    const src = (y * width + x) * 4, dst = 54 + (height - 1 - y) * stride + x * 3;
    data[dst] = rgba[src+2];
    data[dst+1] = rgba[src+1];
    data[dst+2] = rgba[src];
  }
  return data;
}

async function generate() {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH });
  try {
    const page = await browser.newPage();
    async function render(width, height = width, panel) {
      const svg = panel
        ? `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">${panel}</svg>`
        : tide;
      const result = await page.evaluate(async ({svg, width, height, raw}) => {
        const image = new Image();
        image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
        await image.decode();
        const scale = width >= 512 ? 2 : 4;
        const large = document.createElement("canvas");
        large.width = width * scale;
        large.height = height * scale;
        large.getContext("2d").drawImage(image, 0, 0, large.width, large.height);
        const canvas = document.createElement("canvas");
        canvas.width = width;
        canvas.height = height;
        const ctx = canvas.getContext("2d");
        ctx.imageSmoothingQuality = "high";
        ctx.drawImage(large, 0, 0, width, height);
        return raw ? Array.from(ctx.getImageData(0, 0, width, height).data) : canvas.toDataURL().split(",")[1];
      }, {svg, width, height, raw: !!panel});
      return panel ? bitmap(result, width, height) : Buffer.from(result, "base64");
    }
    const frames = [];
    for (const size of [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]) {
      const png = await render(size);
      frames.push(png);
      if (size === 32 || size === 128) write(`${size}x${size}.png`, png);
    }
    write("icon.ico", ico(frames));
    write("icon.png", await render(1024));
    write("header.bmp", await render(150, 57, header));
    write("sidebar.bmp", await render(164, 314, sidebar));
  } finally {
    await browser.close();
  }
}
generate().catch(error => {console.error(error); process.exitCode = 1});
