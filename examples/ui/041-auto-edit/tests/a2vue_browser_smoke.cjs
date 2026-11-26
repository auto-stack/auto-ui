// PLAN-120（T-06，V-04）：041 的 A2Vue 浏览器档冒烟脚本。
//
// 用法：node tests/a2vue_browser_smoke.cjs <已构建的生成工程目录>
//   - 工程目录需已 `pnpm install && vite build`（见计划 §8 T-06 的准备档说明）；
//   - 需要可解析的 `playwright`（NODE_PATH 或工程 node_modules）；
//   - Chromium 可执行文件用 `P120_CHROMIUM` 指定，缺省走 Playwright 自带浏览器；
//   - 端口用 `P120_A2VUE_PORT`（缺省 4179）。
//
// 输出 `P120_A2VUE_OK` 表示挂载 + 菜单 + 保存对话框（确认写出 / 取消）全部通过；
// 失败时打印细节并以非零码退出。宿主注入的最小工程文件用 `__AUTO_UI_ENV` /
// `__AUTO_UI_FILES`（与 widgetHost.ts 的浏览器面合同一致）。
const { spawn } = require('child_process');
const path = require('path');

const project = process.argv[2];
if (!project) {
  console.error('P120_A2VUE_FAIL missing project directory');
  process.exit(2);
}
const port = process.env.P120_A2VUE_PORT || '4179';
const isWindows = process.platform === 'win32';
const vite = path.join(project, 'node_modules', '.bin', isWindows ? 'vite.cmd' : 'vite');

function startPreview() {
  const child = spawn(vite, ['preview', '--port', port, '--strictPort'], {
    cwd: project,
    stdio: 'ignore',
    detached: false,
    // Windows 的 `vite.cmd` 必须经 shell 启动（Node 25 直接 spawn .cmd 报 EINVAL）。
    shell: isWindows,
  });
  return child;
}

async function waitForServer(url, deadlineMs) {
  const end = Date.now() + deadlineMs;
  while (Date.now() < end) {
    try {
      const response = await fetch(url);
      if (response.ok) return;
    } catch {
      // not up yet
    }
    await new Promise(resolve => setTimeout(resolve, 200));
  }
  throw new Error(`preview server did not start at ${url}`);
}

(async () => {
  const server = startPreview();
  const url = `http://127.0.0.1:${port}/`;
  try {
    await waitForServer(url, 30000);
    const { chromium } = require('playwright');
    const executablePath = process.env.P120_CHROMIUM || undefined;
    const browser = await chromium.launch(executablePath ? { executablePath } : {});
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    const errors = [];
    page.on('pageerror', event => errors.push(String(event && event.message).slice(0, 300)));
    await page.addInitScript(() => {
      globalThis.__AUTO_UI_ENV = { AUTO_PROJECT_DIR: '/project', AUTO_OPEN_PATH: '' };
      globalThis.__AUTO_UI_FILES = { '/project/src/front/app.at': '// app.at\n' };
    });
    await page.goto(url, { waitUntil: 'networkidle', timeout: 90000 });
    await page.waitForTimeout(800);

    const mounted = await page.evaluate(() => {
      const text = document.body.innerText;
      return {
        menubar: text.includes('文件') && text.includes('帮助'),
        editor: document.querySelectorAll('.cm-editor').length > 0,
        status: /\b\d+:\d+\b/.test(text),
        literal: text.includes('${'),
      };
    });
    if (!mounted.menubar || !mounted.editor || !mounted.status || mounted.literal) {
      throw new Error(`mount check failed: ${JSON.stringify(mounted)}`);
    }

    // B1 回归：虚拟工程树的 id 必须是相对根的全路径（嵌套目录不能丢祖先段）。
    const treeIds = await page.evaluate(() => {
      const raw = globalThis.__a2xWidgetHost.fs_tree('/project', 4);
      const ids = [];
      const walk = nodes => {
        for (const node of nodes) {
          ids.push(node.id);
          walk(node.children ?? []);
        }
      };
      walk(JSON.parse(raw));
      return ids;
    });
    if (!treeIds.includes('src/front/app.at')) {
      throw new Error(`fs.tree lost nested ids: ${JSON.stringify(treeIds)}`);
    }



    // 打开 Console 面板：保存/取消的终态日志在面板里可见（关闭态不渲染）。
    await page.locator('summary', { hasText: '视图' }).first().click();
    await page.waitForTimeout(120);
    await page.locator('[role=menuitemcheckbox]').first().click();
    await page.waitForTimeout(300);

    await page.evaluate(() => {
      const button = Array.from(document.querySelectorAll('button'))
        .find(candidate => (candidate.textContent || '').trim() === '保存' && !candidate.closest('[role=menu]'));
      if (button) button.click();
    });
    await page.waitForTimeout(1200);
    const dialog = await page.evaluate(() => {
      const modal = document.querySelector('dialog');
      return modal ? { text: modal.innerText.slice(0, 120), buttons: modal.querySelectorAll('button').length } : null;
    });
    if (dialog === null) throw new Error('the save dialog did not open');

    await page.evaluate(() => {
      const modal = document.querySelector('dialog');
      const confirm = modal && Array.from(modal.querySelectorAll('button')).find(candidate => (candidate.textContent || '').trim() === '保存');
      if (confirm) confirm.click();
    });
    await page.waitForTimeout(1500);
    const saved = await page.evaluate(() => ({
      dialogs: document.querySelectorAll('dialog').length,
      exists: globalThis.__a2xWidgetHost ? globalThis.__a2xWidgetHost.file_exists('/project/untitled.at') : false,
      content: globalThis.__a2xWidgetHost ? globalThis.__a2xWidgetHost.file_read_text('/project/untitled.at') : '',
    }));
    if (saved.dialogs !== 0 || !saved.exists || !saved.content.includes('预填')) {
      throw new Error(`save check failed: ${JSON.stringify({ dialogs: saved.dialogs, exists: saved.exists, size: saved.content.length })}`);
    }

    // 取消路径：先「新建」清掉活动 tab 的路径（否则第二次「保存」直接写盘、
// 不会再开对话框），再开一次对话框并点取消。
    await page.evaluate(() => {
      const button = Array.from(document.querySelectorAll('button'))
        .find(candidate => (candidate.textContent || '').trim() === '新建' && !candidate.closest('[role=menu]'));
      if (button) button.click();
    });
    await page.waitForTimeout(600);
    await page.evaluate(() => {
      const button = Array.from(document.querySelectorAll('button'))
        .find(candidate => (candidate.textContent || '').trim() === '保存' && !candidate.closest('[role=menu]'));
      if (button) button.click();
    });
    await page.waitForTimeout(1000);
    await page.evaluate(() => {
      const modal = document.querySelector('dialog');
      const cancel = modal && Array.from(modal.querySelectorAll('button')).find(candidate => (candidate.textContent || '').trim() === '取消');
      if (cancel) cancel.click();
    });
    await page.waitForTimeout(1200);
    const cancelled = await page.evaluate(() => ({ dialogs: document.querySelectorAll('dialog').length }));
    // 取消的可观察信号：点「取消」后对话框收起——这只能由宿主泵回写的
    // `active:false` 投影触发（无泵时 `fd_active` 永远为真）。console 面板的
    // 文本行受 Vue 面 R-tier `console_*` 原生实现影响，不在此断言。
    if (cancelled.dialogs !== 0) {
      throw new Error(`cancel check failed: ${JSON.stringify(cancelled)}`);
    }

    // B3 回归：menubar 的条目激活与外部按下都要收起菜单。
    const menu = await page.evaluate(() => {
      const details = document.querySelector('details.ace-menubar-menu');
      if (!details) return { missing: true };
      const summary = details.querySelector('summary');
      summary.click();
      const opened = details.open;
      const item = details.querySelector('[role="menu"] [role="menuitem"]');
      item.click();
      const afterItem = details.open;
      summary.click();
      document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
      const afterOutside = details.open;
      return { opened, afterItem, afterOutside };
    });
    if (menu.missing || !menu.opened || menu.afterItem || menu.afterOutside) {
      throw new Error(`menubar dismissal failed: ${JSON.stringify(menu)}`);
    }
    if (errors.length !== 0) throw new Error(`page errors: ${errors.join(' | ')}`);
    await browser.close();
    console.log(`P120_A2VUE_OK port=${port} mount=1 dialog=1 save=1 cancel=1`);
  } catch (error) {
    console.log(`P120_A2VUE_FAIL ${String(error && error.message).slice(0, 500)}`);
    process.exitCode = 1;
  } finally {
    // Windows 上 shell 启动的预览进程要按进程树结束，否则 Node 事件循环会
    // 一直被它占住（脚本打印结果后挂起）。
    try {
      if (isWindows) {
        spawn('taskkill', ['/pid', String(server.pid), '/T', '/F'], { stdio: 'ignore' });
      } else {
        server.kill();
      }
    } catch {
      // best effort
    }
    setTimeout(() => process.exit(process.exitCode ?? 0), 200);
  }
})();