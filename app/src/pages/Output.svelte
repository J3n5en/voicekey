<script lang="ts">
  import { app, save } from "../lib/store.svelte";
  import { onMount, untrack } from "svelte";
  import { call, type Insertion, type LearnCandidate, type LearnDiff, type LearnRecent, type Rule } from "../lib/api";
  const s = $derived(app.s!);
  const all = $derived(s.channel === "all");
  const panelModes = [["remember", "记住上次"], ["collapsed", "默认收起"], ["expanded", "默认展开"]] as const;
  const punctModes = [["keep", "保留全部"], ["trailing", "只去句尾"], ["strip", "去掉全部"]] as const;

  // 规则行编辑本地草稿，失焦或增删时才写回设置；上限与 crates/core/src/lexicon.rs 的 MAX_RULES 一致
  const MAX_RULES = 200;
  const MAX_FROM = 32;
  const MAX_TO = 64;
  const blank = (): Rule => ({ from: "", to: "" });
  // 只在打开页面时读一次设置，之后以本地草稿为准：保存回的 settings 事件不会把用户正在编辑的行改掉
  let rows = $state<Rule[]>(untrack(() => s.replacements.map((r) => ({ ...r }))));
  const commit = () => save({ replacements: rows.map((r) => ({ ...r })) });

  // 从纠正中学习：只对比 voicekey 自己记下的上屏文字和用户贴回来的改好的句子，从不读取其他应用的输入框
  let recent = $state<Insertion | null>(null);
  // 打开编辑时定格原句：编辑期间窗口重新获得焦点会刷新 recent，但对比仍以用户看到的那句为准
  let before = "";
  let draft = $state<string | null>(null);
  let picks = $state<(LearnCandidate & { on: boolean })[] | null>(null);
  let note = $state("");
  const refreshRecent = async () => {
    recent = (await call<LearnRecent>("learn_recent")).items[0] ?? null;
  };
  onMount(() => {
    refreshRecent();
    window.addEventListener("focus", refreshRecent);
    return () => window.removeEventListener("focus", refreshRecent);
  });
  const closeLearn = () => { draft = null; picks = null; note = ""; };
  async function diff() {
    if (draft === null) return;
    const d = await call<LearnDiff>("learn_diff", { before, after: draft });
    // too_large 时可能仍有短的候选：照样列出来，同时提示超长的那部分建议手动加
    const n = d.candidates.length;
    note = d.too_large ? (n ? "有的改动太大没有列出，建议手动加一条" : "这句改动太大，建议手动加一条") : n ? "" : "这句话没有值得记的改动";
    picks = n ? d.candidates.map((c) => ({ ...c, on: true })) : null;
  }
  async function learnAdd() {
    const chosen = (picks ?? []).filter((c) => c.on).map((c) => c.rule);
    if (chosen.length) rows = await call<Rule[]>("learn_add", { rules: rows.map((r) => ({ ...r })), candidates: chosen });
    closeLearn();
  }
  async function clearRecent() {
    await call("learn_clear");
    recent = null;
    closeLearn();
  }
</script>

<h2>输出</h2>
<div class="sub">识别结果如何进入输入框。</div>
<div class="group">
  <div class="row">
    <div class="lbl">边说边上屏<small>{all ? "「多渠道」模式下需先挑选结果，此项不可用" : "识别中的文字实时打到光标处，结束后按定稿修正；关闭后改为结束时一次性粘贴"}</small></div>
    <button class="sw" class:on={s.streaming} disabled={all} onclick={() => save({ streaming: !s.streaming })} aria-label="边说边上屏"></button>
  </div>
  <div class="row">
    <div class="lbl">胶囊显示实时文字<small>在屏幕底部胶囊中预览识别内容</small></div>
    <button class="sw" class:on={s.liveText} onclick={() => save({ liveText: !s.liveText })} aria-label="胶囊显示实时文字"></button>
  </div>
  <div class="row">
    <div class="lbl">多渠道候选窗<small>{s.pickPanelStart === "remember" ? "首次展开，以后按最后一次手动收展的状态打开。" : s.pickPanelStart === "expanded" ? "每次新录音先显示候选列表。" : "每次新录音先显示小胶囊。"}录音中仍可随时切换，出结果待选择时自动展开。</small></div>
    <div class="segc" role="group" aria-label="多渠道候选窗开始方式">
      {#each panelModes as [mode, label]}
        <button type="button" class:on={s.pickPanelStart === mode} aria-pressed={s.pickPanelStart === mode} onclick={() => save({ pickPanelStart: mode })}>{label}</button>
      {/each}
    </div>
  </div>
  <div class="row">
    <div class="lbl">上屏标点<small>{s.punctuationMode === "trailing" ? "只去句尾标点：保留句中的逗号、顿号、分号、冒号，去掉结尾的句号、叹号、问号" : s.punctuationMode === "strip" ? "上屏前删掉逗号、句号等全部标点；小数点、千分位、时间和网址中的符号保留" : "模型给什么就上屏什么"}</small></div>
    <div class="segc" role="group" aria-label="上屏标点">
      {#each punctModes as [mode, label]}
        <button type="button" class:on={s.punctuationMode === mode} aria-pressed={s.punctuationMode === mode} onclick={() => save({ punctuationMode: mode })}>{label}</button>
      {/each}
    </div>
  </div>
  <div class="row">
    <div class="lbl">无输入位置时也强制上屏<small>开启后即使识别不到输入框也会直接粘贴，可能贴到错误位置，默认关闭</small></div>
    <button class="sw" class:on={s.forcePasteWithoutTarget} onclick={() => save({ forcePasteWithoutTarget: !s.forcePasteWithoutTarget })} aria-label="无输入位置时也强制上屏"></button>
  </div>
  <div class="row">
    <div class="lbl">上屏同时复制到剪贴板<small>上屏后把本轮定稿留在剪贴板，可再次粘贴；默认关闭，关闭时借用剪贴板粘贴后会恢复原内容</small></div>
    <button class="sw" class:on={s.copyOutput} onclick={() => save({ copyOutput: !s.copyOutput })} aria-label="上屏同时复制到剪贴板"></button>
  </div>
</div>

<div class="group">
  <div class="row">
    <div class="lbl">自定义替换<small>识别出的错词在上屏前换成正确词，只存本机，不随语音请求发送。先替换再按「上屏标点」清理；最长匹配优先，同时有「恩锁科技→EnsoCode」和「恩锁→Enso」时「恩锁科技」只换成 EnsoCode；区分大小写。标着「学到」的是从你的纠正中学到的规则，和手填的一样永久保存，不会过期，可随时撤销。</small></div>
  </div>
  <div class="row">
    <div class="lbl">从我的纠正中学习<small>上屏的字认错了，把改好的整句贴回这里，对比后记成替换规则；只对比 voicekey 自己上屏过的文字，不读取其他应用的输入框。你确认的规则永久保存，可随时撤销；用来对比的最近上屏文字只临时保留，最多 10 条，24 小时后自动清理，不影响已学到的规则</small></div>
    <button class="sw" class:on={s.learnFromCorrections} onclick={() => { save({ learnFromCorrections: !s.learnFromCorrections }); closeLearn(); }} aria-label="从我的纠正中学习"></button>
  </div>
  {#if s.learnFromCorrections}
    <div class="row">
      <div class="lbl">最近一条上屏<small class="last">{recent?.text.trim() || "还没有记录"}</small></div>
      <button class="btn" disabled={!recent || draft !== null} onclick={() => { before = recent!.text; draft = before; picks = null; note = ""; }}>我刚才改过</button>
    </div>
    {#if draft !== null}
      <div class="row col">
        {#if picks}
          {#each picks as c}
            <label class="pick">
              <input type="checkbox" bind:checked={c.on} />
              <span>{c.rule.from} → {c.rule.to || "（空）"}</span>
              {#if !c.rule.to}<small>删除</small>{/if}
              {#if c.occurrences > 1}<small>该词在原句出现了 {c.occurrences} 次</small>{/if}
            </label>
          {/each}
          {#if note}<small>{note}</small>{/if}
          <div class="pair">
            <button class="btn" onclick={closeLearn}>取消</button>
            <button class="btn pri" disabled={!picks.some((c) => c.on)} onclick={learnAdd}>确定</button>
          </div>
        {:else}
          <textarea class="in ta" rows="3" spellcheck="false" aria-label="改好的句子" bind:value={draft} oninput={() => (note = "")}></textarea>
          {#if note}<small>{note}</small>{/if}
          <div class="pair">
            <button class="btn" onclick={closeLearn}>取消</button>
            <button class="btn pri" onclick={diff}>确定</button>
          </div>
        {/if}
      </div>
    {/if}
  {/if}
  <div class="row">
    <div class="lbl">最近上屏记录<small>最近上屏的文字只存本机，最多 10 条，24 小时后自动清理；只用于和你改好的句子对比，清除它不影响已学到的规则</small></div>
    <button class="btn" disabled={!recent} onclick={clearRecent}>清除最近上屏记录</button>
  </div>
  <div class="row col">
    {#each rows as r, i}
      <div class="pair">
        <input class="in" type="text" spellcheck="false" maxlength={MAX_FROM} aria-label="错词" placeholder="错词，例如 恩锁" bind:value={r.from} onblur={commit} />
        <input class="in" type="text" spellcheck="false" maxlength={MAX_TO} aria-label="正确词" placeholder="正确词，例如 Enso" bind:value={r.to} onblur={commit} />
        {#if r.source === "learned"}<span class="pill">学到</span>{/if}
        <button class="btn" onclick={() => { rows.splice(i, 1); commit(); }}>{r.source === "learned" ? "撤销" : "删除"}</button>
      </div>
    {/each}
    {#if rows.length < MAX_RULES}
      <button class="btn" onclick={() => { rows.push(blank()); commit(); }}>添加一条</button>
    {:else}
      <small class="err">最多 {MAX_RULES} 条；先删掉几条再加</small>
    {/if}
    <small>单条错词最多 {MAX_FROM} 字、正确词最多 {MAX_TO} 字；错词首尾的空白会被去掉，正确词原样上屏</small>
  </div>
</div>

<style>
  .in { width: 280px; flex: none; border: 1px solid var(--line); background: var(--card2); border-radius: var(--rs); padding: 5px 10px; outline: none; -webkit-user-select: text; user-select: text; cursor: text; }
  .in:focus { border-color: var(--accent); }
  .in::placeholder { color: var(--fg3); }
  .row.col { flex-direction: column; align-items: stretch; gap: 6px; }
  .row.col small { color: var(--fg3); font-size: 11.5px; }
  .row.col small.err { color: var(--err); }
  .pair { display: flex; gap: 6px; align-items: center; }
  .pair .in { flex: 1; width: auto; min-width: 0; }
  .ta { width: auto; resize: vertical; font: inherit; }
  .last { white-space: pre-wrap; word-break: break-all; }
  .pick { display: flex; gap: 8px; align-items: center; }
  .pick small { color: var(--fg3); }
</style>
