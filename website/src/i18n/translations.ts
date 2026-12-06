export type LocaleKey = 'zh' | 'en' | 'ja';

export interface SupportedLocale {
  key: LocaleKey;
  code: string;
  label: string;
  shortLabel: string;
  href: string;
}

export const supportedLocales: SupportedLocale[] = [
  { key: 'zh', code: 'zh-CN', label: '简体中文', shortLabel: '中文', href: '/' },
  { key: 'en', code: 'en', label: 'English', shortLabel: 'EN', href: '/en/' },
  { key: 'ja', code: 'ja', label: '日本語', shortLabel: 'JA', href: '/ja/' },
];

export interface TranslationDictionary {
  htmlLang: string;
  head: {
    title: string;
    description: string;
  };
  nav: {
    docs: string;
    docsHref: string;
    reader: string;
    language: string;
  };
  hero: {
    slogan: string;
    description1: string;
    description2: string;
    quickstart: string;
    quickstartHref: string;
    reader: string;
  };
  demo: {
    eyebrow: string;
    title: string;
    description: string;
    fileName: string;
    narratorDefault: string;
    editLabel: string;
    loading: string;
    line: string;
    breakLoop: string;
    scriptCompleted: string;
    attachedDecorators: string;
    choicePrompt: string;
    restartBtn: string;
    restartTitle: string;
    nextBtn: string;
  };
  pillars: {
    eyebrow: string;
    title: string;
    p1: { title: string; desc: string };
    p2: { title: string; desc: string };
    p3: { title: string; desc: string };
    p4: { title: string; desc: string };
  };
  footer: {
    copyright: string;
    tagline: string;
    docs: string;
    reader: string;
  };
}

export const translations: Record<LocaleKey, TranslationDictionary> = {
  zh: {
    htmlLang: 'zh-CN',
    head: {
      title: 'Ktory · 用写剧本的方式写游戏',
      description: '面向对白驱动游戏的叙事创作与接入系统',
    },
    nav: {
      docs: '文档中心',
      docsHref: '/01-overview/01-introduction/',
      reader: '在线试读器',
      language: '选择语言',
    },
    hero: {
      slogan: '用写剧本的方式写游戏',
      description1: '面向对白驱动游戏的叙事创作与接入系统',
      description2: '',
      quickstart: '快速上手',
      quickstartHref: '/01-overview/02-quickstart/',
      reader: '在线试读器',
    },
    demo: {
      eyebrow: 'Screenplay Syntax & Discrete Step',
      title: '剧本语法与离散步进',
      description: '修改左侧剧本，预览会从头运行。逐拍推进，或选择分支来查看不同的对白。',
      editLabel: '编辑剧本',
      loading: '加载中…',
      line: '行',
      breakLoop: '退出循环',
      fileName: 'sample.ktr',
      narratorDefault: '旁白',
      scriptCompleted: '“剧本执行完毕。”',
      attachedDecorators: 'Attached Decorators (Tags):',
      choicePrompt: '请选择推进分支 (Click to Select)：',
      restartBtn: 'Restart (重置)',
      restartTitle: '重新开始 (Restart from Beat 1)',
      nextBtn: 'Next (推进下一拍)',
    },
    pillars: {
      eyebrow: 'Core Pillars',
      title: '四大核心架构支柱',
      p1: {
        title: 'Anchor-Decorator 模型',
        desc: '对白与指令作锚点，修饰符作演出。基础剧情结构与具体资源、动画和显示方式分开维护。',
      },
      p2: {
        title: '宿主负责呈现与时间',
        desc: 'Ktory 剧本处理剧情拓扑、选择与会话记录；游戏引擎处理游戏状态、资源、渲染、时钟和原始输入。',
      },
      p3: {
        title: '共享 C# 核心',
        desc: '一套核心，多端通用。无外部依赖，目标 .NET 标准库。',
      },
      p4: {
        title: '单文件内联多语言',
        desc: '一次性维护同文件译文。保留所有剧情拓扑、选择与演出效果。',
      },
    },
    footer: {
      copyright: 'Ktory © 2026',
      tagline: 'Designed with Editorial Ink aesthetic for game storytellers.',
      docs: 'Documentation',
      reader: 'Reader',
    },
  },
  en: {
    htmlLang: 'en',
    head: {
      title: 'Ktory — Narrative Authoring & Integration',
      description: 'Authoring and integration for dialogue-driven games, keeping text and story flow in .ktr and aiming to reduce repeated settings and scene-specific wiring.',
    },
    nav: {
      docs: 'Documentation',
      docsHref: '/en/01-overview/01-introduction/',
      reader: 'Online Reader',
      language: 'Language',
    },
    hero: {
      slogan: 'Narrative Authoring & Integration',
      description1: 'An authoring and integration system for dialogue-driven games.',
      description2: 'Keep story flow in .ktr. Speaker default decorators reduce repeated settings; configurable resources and explicit presentation handoffs remain planned.',
      quickstart: 'Quickstart',
      quickstartHref: '/en/01-overview/02-quickstart/',
      reader: 'Online Reader',
    },
    demo: {
      eyebrow: 'Screenplay Syntax & Discrete Step',
      title: 'Script Syntax & Discrete Stepping',
      description: 'Edit the script to restart the preview. Advance one beat at a time or choose a branch to try another path.',
      editLabel: 'Edit script',
      loading: 'Loading…',
      line: 'Line',
      breakLoop: 'Exit loop',
      fileName: 'sample.en.ktr',
      narratorDefault: 'Narrator',
      scriptCompleted: '"Script execution completed."',
      attachedDecorators: 'Attached Decorators (Tags):',
      choicePrompt: 'Select a branch to proceed (Click to Select):',
      restartBtn: 'Restart',
      restartTitle: 'Restart from Beat 1',
      nextBtn: 'Next (Advance Beat)',
    },
    pillars: {
      eyebrow: 'Core Pillars',
      title: 'Four Core Architectural Pillars',
      p1: {
        title: 'Anchor-Decorator Model',
        desc: 'Dialogue and directives form logical stopping points. Decorators carry presentation cues and arguments, separating narrative structure from resources, animation and display.',
      },
      p2: {
        title: 'Host-Owned Rendering and Time',
        desc: 'The core owns narrative flow, choices and session history. The host owns world state, resources, rendering, clocks and raw input, and decides when to request another beat.',
      },
      p3: {
        title: 'Shared C# Core',
        desc: 'The core targets netstandard2.1 without external NuGet dependencies. Reader tools use net9.0; the Unity publishing workflow bundles shared sources as com.ktory.unity.',
      },
      p4: {
        title: 'Single-File Inline Localization',
        desc: 'Keep translations in one file with @locale. The core selects requested text or a default-language fallback, preserving narrative position and session history when switching languages.',
      },
    },
    footer: {
      copyright: 'Ktory Narrative Script System © 2026',
      tagline: 'Designed with Editorial Ink aesthetic for game storytellers.',
      docs: 'Documentation',
      reader: 'Reader',
    },
  },
  ja: {
    htmlLang: 'ja',
    head: {
      title: 'Ktory — 対話を中心とするゲームの物語制作と接続',
      description: '対話を中心とするゲームの物語制作・接続システム。.ktr で物語をまとめ、設定の繰り返しと場面ごとの接続作業の削減を目指します。',
    },
    nav: {
      docs: 'ドキュメント',
      docsHref: '/ja/01-overview/01-introduction/',
      reader: 'オンライン試読器',
      language: '言語切替',
    },
    hero: {
      slogan: '対話を中心とする物語制作と接続',
      description1: '対話を中心とするゲームのための物語制作・接続システム。',
      description2: '.ktr に物語を集約。話者の既定修飾子で繰り返しの設定を減らします。リソースの関連付けと明示的な演出の受け渡しは今後の目標です。',
      quickstart: 'クイックスタート',
      quickstartHref: '/ja/01-overview/02-quickstart/',
      reader: 'オンライン試読器',
    },
    demo: {
      eyebrow: 'Screenplay Syntax & Discrete Step',
      title: '脚本構文と離散ステップ',
      description: '脚本を書き換えると、プレビューは先頭から再生されます。一拍ずつ進めたり、選択肢を選んで分岐を試したりできます。',
      editLabel: '脚本を編集',
      loading: '読み込み中…',
      line: '行',
      breakLoop: 'ループを抜ける',
      fileName: 'sample.ja.ktr',
      narratorDefault: 'ナレーション',
      scriptCompleted: '「スクリプトの実行が完了しました。」',
      attachedDecorators: 'Attached Decorators (Tags):',
      choicePrompt: '進行する分岐を選択してください (Click to Select)：',
      restartBtn: 'Restart (リセット)',
      restartTitle: '最初からやり直す (Beat 1 からリセット)',
      nextBtn: 'Next (次の拍へ)',
    },
    pillars: {
      eyebrow: 'Core Pillars',
      title: '4つのコア設計思想',
      p1: {
        title: 'Anchor-Decorator モデル',
        desc: 'セリフと指令は論理的な停止点を作り、修飾子は演出意図と引数を持ちます。物語構造とリソース、動作、表示方法を分けて管理します。',
      },
      p2: {
        title: '表示と時間はホストが管理',
        desc: 'コアは物語の制御、選択肢、履歴を管理します。ホストはゲーム状態、リソース、描画、時計、入力を管理し、次の拍へ進む時点を決めます。',
      },
      p3: {
        title: '共通の C# コア',
        desc: 'コアは netstandard2.1 を対象とし、外部 NuGet 依存はありません。試読ツールは net9.0 を使い、Unity 公開処理で共有ソースを com.ktory.unity にまとめます。',
      },
      p4: {
        title: '単一ファイル内インライン多言語',
        desc: '@locale で同一ファイルの訳文を管理します。要求言語または既定言語を選び、実行中の切替でも物語の位置とセッション履歴を維持します。',
      },
    },
    footer: {
      copyright: 'Ktory Narrative Script System © 2026',
      tagline: '物語を紡ぐクリエイターのための Editorial Ink デザイン。',
      docs: 'ドキュメント',
      reader: '試読器',
    },
  },
};
