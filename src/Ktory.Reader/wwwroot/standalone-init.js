(function () {
  try {
    var supported = ['zh', 'en', 'ja'];
    var preferred;
    try { preferred = localStorage.getItem('ktory-locale'); } catch {}
    if (!preferred || supported.indexOf(preferred) === -1) {
      preferred = 'en';
      var langs = navigator.languages || [navigator.language || ''];
      for (var i = 0; i < langs.length; i++) {
        var l = (langs[i] || '').toLowerCase().trim();
        if (l.indexOf('zh') === 0) { preferred = 'zh'; break; }
        if (l.indexOf('ja') === 0) { preferred = 'ja'; break; }
        if (l.indexOf('en') === 0) { preferred = 'en'; break; }
      }
    }
    document.documentElement.lang = preferred === 'zh' ? 'zh-CN' : preferred;
    window.__KTORY_INITIAL_LOCALE__ = preferred;

    window.__KTORY_I18N__ = {
      'zh': {
        tagline: '轻量 · 优雅 · 对白驱动的叙事创作与接入系统',
        sampleTitle: '尝试示例剧本',
        writeTitle: '撰写我的剧本',
        home: '官网',
        homeTitle: '访问 Ktory 官网',
        langSwitcherTitle: '界面语言', primaryLanguage: '主语言', automatic: '自动', secondaryLanguage: '副语言', secondaryOff: '关闭',
        autoPlayTitle: '自动阅读模式 (A)',
        restartTitle: '重新从头开始试读 (R)',
        homeUrl: 'https://ktory.ink',
        ready: '就绪',
        stepHint: '点击页面或按 [空格] 推进阅读 ▾',
        hintAdvance: '推进',
        continueLabel: '继续',
        hintAuto: '自动阅读',
        hintRestart: '重新开始',
        hintEditor: '编辑器',
        editorTitle: '剧本编辑器 (.ktr)',
        editorToggleTitle: '展开 / 收起编辑器 (E)',
        editorCloseTitle: '关闭 (Esc)',
        editorResizeTitle: '按住拖拽调整宽度',
        catalogLabel: '内置示例剧本',
        sourceLabel: '脚本源码 (.ktr)',
        uploadLabel: '上传剧本',
        uploadTitle: '上传本地 .ktr 文件并试读',
        downloadLabel: '下载 .ktr',
        downloadTitle: '将当前脚本下载为 .ktr 文件',
        copyLabel: '复制脚本',
        copyTitle: '复制当前脚本到剪贴板',
        copiedLabel: '已复制',
        runLabel: '重新加载并试读',
        samplePlaceholder: '选择示例剧本',
        uploadedTag: '上传',
        parseErrorPrefix: '解析错误: ',
        uploadErrorPrefix: '读取剧本文件失败: ',
        errorRetryLabel: '重试',
        errorResetLabel: '重置示例'
      },
      'en': {
        tagline: 'Lightweight, elegant, dialogue-driven narrative engine and runtime',
        sampleTitle: 'Try Sample Script',
        writeTitle: 'Write My Script',
        home: 'Home',
        homeTitle: 'Visit Ktory Homepage',
        langSwitcherTitle: 'Interface language', primaryLanguage: 'Story', automatic: 'Auto', secondaryLanguage: 'Translation', secondaryOff: 'Off',
        autoPlayTitle: 'Auto-advance mode (A)',
        restartTitle: 'Restart from beginning (R)',
        homeUrl: 'https://ktory.ink/en/',
        ready: 'Ready',
        stepHint: 'Click screen or press [Space] to advance ▾',
        hintAdvance: 'Advance',
        continueLabel: 'Continue',
        hintAuto: 'Auto-read',
        hintRestart: 'Restart',
        hintEditor: 'Editor',
        editorTitle: 'Script Editor (.ktr)',
        editorToggleTitle: 'Toggle editor (E)',
        editorCloseTitle: 'Close (Esc)',
        editorResizeTitle: 'Drag to resize',
        catalogLabel: 'Built-in samples',
        sourceLabel: 'Script source (.ktr)',
        uploadLabel: 'Upload script',
        uploadTitle: 'Upload a local .ktr file and preview it',
        downloadLabel: 'Download .ktr',
        downloadTitle: 'Download current script as a .ktr file',
        copyLabel: 'Copy script',
        copyTitle: 'Copy current script to clipboard',
        copiedLabel: 'Copied',
        runLabel: 'Reload & preview',
        samplePlaceholder: 'Choose a sample',
        uploadedTag: 'Uploaded',
        parseErrorPrefix: 'Parse error: ',
        uploadErrorPrefix: 'Failed to read script file: ',
        errorRetryLabel: 'Retry',
        errorResetLabel: 'Reset sample'
      },
      'ja': {
        tagline: '軽量・優雅・対話主導のシナリオ制作・接続システム',
        sampleTitle: 'サンプルを試読',
        writeTitle: '脚本を作成する',
        home: '公式サイト',
        homeTitle: 'Ktory 公式サイトへ',
        langSwitcherTitle: '表示言語', primaryLanguage: '主言語', automatic: '自動', secondaryLanguage: '副言語', secondaryOff: 'オフ',
        autoPlayTitle: '自動進行モード (A)',
        restartTitle: '最初からやり直す (R)',
        homeUrl: 'https://ktory.ink/ja/',
        ready: '準備完了',
        stepHint: '画面クリックまたは [Space] で進行 ▾',
        hintAdvance: '進行',
        continueLabel: '進む',
        hintAuto: '自動進行',
        hintRestart: '最初から',
        hintEditor: 'エディタ',
        editorTitle: 'スクリプトエディタ (.ktr)',
        editorToggleTitle: 'エディタを開く / 閉じる (E)',
        editorCloseTitle: '閉じる (Esc)',
        editorResizeTitle: 'ドラッグで幅を変更',
        catalogLabel: '内蔵サンプル',
        sourceLabel: 'スクリプトソース (.ktr)',
        uploadLabel: 'スクリプトを読み込む',
        uploadTitle: 'ローカルの .ktr ファイルを読み込んで試読',
        downloadLabel: '.ktr を保存',
        downloadTitle: '現在のスクリプトを .ktr ファイルとして保存',
        copyLabel: 'スクリプトをコピー',
        copyTitle: '現在のスクリプトをクリップボードにコピー',
        copiedLabel: 'コピーしました',
        runLabel: '再読み込みして試読',
        samplePlaceholder: 'サンプルを選択',
        uploadedTag: 'アップロード',
        parseErrorPrefix: '構文エラー: ',
        uploadErrorPrefix: 'スクリプトファイルの読み込みに失敗しました: ',
        errorRetryLabel: '再試行',
        errorResetLabel: 'サンプルに戻す'
      }
    };

    window.__applyInitialLocale = function () {
      var loc = window.__KTORY_INITIAL_LOCALE__ || 'en';
      var t = window.__KTORY_I18N__[loc] || window.__KTORY_I18N__['en'];
      var tag = document.getElementById('portalTagline');
      if (tag) tag.textContent = t.tagline;
      var st = document.getElementById('portalSampleTitle');
      if (st) st.textContent = t.sampleTitle;
      var wt = document.getElementById('portalWriteTitle');
      if (wt) wt.textContent = t.writeTitle;
      var ht = document.getElementById('navHomeText');
      if (ht) ht.textContent = t.home;
      var gh = document.getElementById('btnGoHome');
      if (gh) { gh.href = t.homeUrl; gh.title = t.homeTitle; }
      var ls = document.getElementById('langSwitcher');
      if (ls) {
        ls.title = t.langSwitcherTitle;
        var btns = ls.querySelectorAll('.pill-btn');
        for (var i = 0; i < btns.length; i++) {
          btns[i].classList.toggle('active', btns[i].getAttribute('data-locale') === loc);
        }
      }
      var ap = document.getElementById('btnAutoPlay');
      if (ap) ap.title = t.autoPlayTitle;
      var rs = document.getElementById('btnRestartSession');
      if (rs) rs.title = t.restartTitle;
      var dst = document.getElementById('dockStatusText');
      if (dst) dst.textContent = t.ready;
      var dsh = document.getElementById('dockStepHint');
      if (dsh) dsh.textContent = t.stepHint;
      var tx = document.querySelectorAll('[data-i18n]');
      for (var j = 0; j < tx.length; j++) {
        var v = t[tx[j].getAttribute('data-i18n')];
        if (v) tx[j].textContent = v;
      }
      var ti = document.querySelectorAll('[data-i18n-title]');
      for (var k = 0; k < ti.length; k++) {
        var tv = t[ti[k].getAttribute('data-i18n-title')];
        if (tv) ti[k].title = tv;
      }
    };
  } catch (e) { }
})();
