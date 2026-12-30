// 音色浏览器：左边选去哪找（收藏、各类乐器、各个位置），右边搜、筛、挑。两个合成器页面共用；要页面里有 el、api、say、lang。
// 清单一次要来（/api/sounds），挑选都在这里做。shortcut: 每次重画整张清单，几千件以上再改成只画看得见的
const Browser = (() => {
  const TEXT = {
    en: { fav: "Favourites", library: "Library", places: "Places", all: "All", mine: "My instruments", beside: "This project", add: "Add folder…", drop: "stop looking in this folder", find: "Search", toggle: "Show or hide the sound browser", filter: "Filters", close: "Close", use: "Type", tags: "Character", owner: "Creator", name: "Name", clear: "clear", none: "Nothing here.", noFav: "Nothing here yet. Click the star next to a sound.", star: "favourite", count: (n) => `${n} sounds`,
      pathAsk: "The path of a sound library (a folder with instruments/ in it), or of one instrument (.yinse.json or its folder):", added: (p) => `Added: ${p}`,
      cat: { synth: "Synths", rack: "Racks", drum: "Drum machines", preset: "Presets", kit: "Drum kits", strike: "Struck", pluck: "Plucked", bow: "Bowed", blow: "Blown", voice: "Voices", slice: "Slices", builtin: "Built-in", held: "Held" },
      kind: { pad: "Pads", keys: "Keys", bass: "Basses", lead: "Leads", pluck: "Plucks", bell: "Bells", fx: "Effects", drums: "Drums", synth: "Synths", guitar: "Guitars", voice: "Voices", chinese: "Chinese", accordion: "Accordions", organ: "Organs", mallet: "Mallets", strings: "Strings", wind: "Winds", choir: "Choirs", brass: "Brass" }, tag: {} },
    zh: { fav: "收藏", library: "音色库", places: "位置", all: "全部", mine: "我的", beside: "这个工程", add: "添加文件夹…", drop: "不再到这个文件夹里找", find: "搜索", toggle: "显示 / 收起音色浏览器", filter: "筛选", close: "收起", use: "类型", tags: "特点", owner: "作者", name: "名称", clear: "清掉", none: "这里没有。", noFav: "还没有。点音色旁边的星就收进来。", star: "收藏", count: (n) => `${n} 件`,
      pathAsk: "一个音色库的文件夹（里面有 instruments/），或者一件乐器（.yinse.json 文件或它的文件夹）的路径：", added: (p) => `加进来了：${p}`,
      cat: { synth: "合成器", rack: "机架", drum: "鼓机", preset: "预设", kit: "鼓组", strike: "敲击", pluck: "弹拨", bow: "拉弦", blow: "吹管", voice: "人声", slice: "切片", builtin: "内置", held: "长音" },
      kind: { pad: "铺底", keys: "键盘", bass: "贝斯", lead: "主音", pluck: "拨弦", bell: "钟", fx: "音效", drums: "鼓", synth: "合成器", guitar: "吉他", voice: "人声", chinese: "民乐", accordion: "手风琴", organ: "风琴", mallet: "槌击", strings: "弦乐", wind: "管乐", choir: "合唱", brass: "铜管" },
      tag: { "in tune": "音高清楚", "bell-like": "像钟", unpitched: "没有音高", harsh: "刺", bright: "亮", warm: "暖", dark: "暗", restless: "躁动", moving: "在动", steady: "平稳", wide: "宽", narrow: "窄", soft: "慢慢起", punchy: "起得快", plucked: "会落下去", held: "能一直响" } },
  };
  const ICON = {
    panel: "M2 3h12v10H2zM6.500 3v10M3.500 5.500h1.500M3.500 8h1.500",
    fav: "M8 2l1.8 3.8 4.2.5-3.1 2.9.8 4.1L8 11.2l-3.7 2.1.8-4.1L2 6.3l4.2-.5z", all: "M2.5 3v10M6 3v10M9 3.5l3.8 9.3", mine: "M8 7.5a2.6 2.6 0 100-5.2 2.6 2.6 0 000 5.2zM3 14c.3-3 2.3-4.5 5-4.5s4.700 1.500 5 4.500", beside: "M3 2.500h6.500L13 6v7.500H3zM9.500 2.500V6H13", dir: "M2 4h4l1.500 1.700H14V13H2z", add: "M2 4h4l1.500 1.700H14V13H2zM8 7.500v3.600M6.200 9.300h3.600",
    synth: "M1.500 8h2.300l1.700-4.500 3 9L10.700 8h3.800", rack: "M2.500 3h11v3h-11zM2.500 6.500h11v3h-11zM2.500 10h11v3h-11z", drum: "M3 3h4v4H3zM9 3h4v4H9zM3 9h4v4H3zM9 9h4v4H9z", preset: "M4 2.500h8v11L8 10.500l-4 3z", kit: "M2 6c0-1.300 2.700-2.300 6-2.300s6 1 6 2.300v5c0 1.300-2.700 2.300-6 2.300S2 12.300 2 11zM2 6c0 1.300 2.700 2.300 6 2.300S14 7.300 14 6",
    strike: "M2.500 13.500l6-6M10.500 7.500a2 2 0 100-4 2 2 0 000 4z", pluck: "M8 13.500C5 10.500 3.500 7.500 3.500 5.500 3.500 3.500 5.500 2.500 8 2.500s4.500 1 4.500 3c0 2-1.500 5-4.500 8z", bow: "M2.500 13.500l11-11M4.500 13.500c4-.5 8.500-5 9-9", blow: "M2 7h7l5-3.500v9L9 9H2z", voice: "M8 9.500a2 2 0 002-2v-3a2 2 0 00-4 0v3a2 2 0 002 2zM4 7.500a4 4 0 008 0M8 11.500v2.500", slice: "M2 5v6M5 3v10M8 6v4M11 2.500v11M14 6v4", builtin: "M4.500 4.500h7v7h-7zM6.500 2v2.500M9.500 2v2.500M6.500 11.500V14M9.500 11.500V14M2 6.500h2.500M2 9.500h2.500M11.500 6.500H14M11.500 9.500H14", held: "M2 8h12",
    find: "M7 11.500a4.500 4.500 0 100-9 4.500 4.500 0 000 9zM10.500 10.500l3.500 3.500", filter: "M2 4h12M4.500 8h7M6.500 12h3", close: "M4 4l8 8M12 4l-8 8",
  };
  const ORDER = ["synth", "rack", "drum", "preset", "kit", "strike", "pluck", "bow", "blow", "voice", "slice"], GROUPS = ["use", "tags", "owner"];
  const T = (k, ...a) => { const v = (TEXT[lang] || TEXT.en)[k]; return typeof v === "function" ? v(...a) : v; }, word = (k, id) => T(k)[id] || id;
  const icon = (id) => { const s = document.createElementNS("http://www.w3.org/2000/svg", "svg"), p = document.createElementNS(s.namespaceURI, "path"); s.setAttribute("viewBox", "0 0 16 16"); s.setAttribute("aria-hidden", "true"); p.setAttribute("d", ICON[id] || ICON.held); s.append(p); return s; };
  const nameOf = (i) => (lang === "zh" && i.zh ? i.zh : i.name.replace(/[-_.]/g, " ").replace(/\b\w/g, (c) => c.toUpperCase()));
  let O = {}, D = { sounds: [], kinds: [], tags: [], favourites: [], added: [] }, view = [], q = "", box = {};
  // 上回停在哪、开着哪几组筛选
  const S = { place: "", sort: "name", down: false, filters: true, shut: ["owner"], on: { use: [], tags: [], owner: [] } };
  try { const old = JSON.parse(localStorage.getItem("muser-browser") || "{}"); for (const k of ["place", "sort"]) if (typeof old[k] === "string") S[k] = old[k]; for (const k of ["down", "filters"]) if (typeof old[k] === "boolean") S[k] = old[k]; if (Array.isArray(old.shut)) S.shut = old.shut; } catch (_) {}
  const keep = () => { try { localStorage.setItem("muser-browser", JSON.stringify({ place: S.place, sort: S.sort, down: S.down, filters: S.filters, shut: S.shut })); } catch (_) {} };

  const inPlace = (i, p) => p === "all" || (p === "fav" ? D.favourites.includes(i.spec) : p === "mine" ? i.mine : p === "beside" ? i.beside : p.startsWith("dir:") ? i.from === p.slice(4) : i.cat === p);
  const has = (i, g, v) => (g === "use" ? i.kind === v : g === "tags" ? i.tags.includes(v) : i.owner === v);
  // 同一组里：类型、作者挑几个就是"或"，特点挑几个要都占
  const fits = (i, g) => !S.on[g].length || (g === "tags" ? S.on[g].every((v) => has(i, g, v)) : S.on[g].some((v) => has(i, g, v)));
  const found = (i) => q.split(/\s+/).every((w) => `${i.spec} ${nameOf(i)} ${i.zh} ${i.owner} ${i.description} ${i.kind && word("kind", i.kind)} ${i.tags.map((x) => `${x} ${word("tag", x)}`).join(" ")}`.toLowerCase().includes(w));

  function paintPlaces() {
    const go = (p) => { S.place = p; S.on = { use: [], tags: [], owner: [] }; keep(); paint(); box.list.scrollTop = 0; };
    const row = (p, label, ic, title) => el("button", { type: "button", class: S.place === p ? "on" : "", "aria-current": S.place === p ? "true" : null, title: title || label, onclick: () => go(p) }, icon(ic), el("span", {}, label));
    const cats = [...new Set(D.sounds.map((i) => i.cat))], at = (c) => (c === "builtin" ? 99 : (ORDER.indexOf(c) + 50) % 50); cats.sort((a, b) => at(a) - at(b));
    box.places.replaceChildren(row("fav", T("fav"), "fav"), el("h3", {}, T("library")), row("all", T("all"), "all"), ...cats.map((c) => row(c, word("cat", c), c)),
      el("h3", {}, T("places")), row("mine", T("mine"), "mine"), ...(D.sounds.some((i) => i.beside) ? [row("beside", T("beside"), "beside")] : []),
      ...D.added.map((p) => el("div", { class: "sb-added" }, row("dir:" + p, p.split("/").filter(Boolean).slice(-1)[0] || p, "dir", p), el("button", { type: "button", title: T("drop"), "aria-label": T("drop"), onclick: async () => { try { await api("/api/source-remove", { path: p }); await load(); } catch (e) { say(e.message, "err"); } } }, "✕"))),
      el("button", { type: "button", title: T("add"), onclick: addFolder }, icon("add"), el("span", {}, T("add"))));
  }
  async function addFolder() {
    let path = null;
    try { path = (await api("/api/pick", {})).path; } catch (e) { if (e.message !== "nothing chosen") path = prompt(T("pathAsk")); }
    if (!path) return;
    try { const r = await api("/api/source", { path }); if (r.spec) O.open(r.spec); else { await load(); say(T("added", r.added), "ok"); } } catch (e) { say(e.message, "err"); }
  }
  function paintFilters(here) {
    const any = GROUPS.some((g) => S.on[g].length); box.filter.className = S.filters || any ? "on" : ""; box.filter.title = T("filter"); box.filter.setAttribute("aria-label", T("filter")); box.filter.setAttribute("aria-expanded", String(S.filters)); box.filters.hidden = !S.filters;
    box.filters.replaceChildren(...GROUPS.map((g) => {
      // 每个词后面的数：别的组照旧，再点上它会剩几件
      const base = here.filter((i) => GROUPS.every((x) => (x === g && g !== "tags") || fits(i, x)));
      const all = g === "use" ? [...new Set([...D.kinds, ...here.map((i) => i.kind)])].filter(Boolean) : g === "tags" ? D.tags : [...new Set(here.map((i) => i.owner))].filter(Boolean).sort();
      const chips = all.map((v) => [v, base.filter((i) => has(i, g, v)).length]).filter(([v, n]) => n || S.on[g].includes(v));
      if (!chips.length || (g === "owner" && all.length < 2)) return null;
      const shut = S.shut.includes(g);
      return el("div", { class: "sb-group" }, el("button", { type: "button", "aria-expanded": String(!shut), onclick: () => { S.shut = shut ? S.shut.filter((x) => x !== g) : [...S.shut, g]; keep(); paint(); } }, el("i", {}, shut ? "▸" : "▾"), T(g), S.on[g].length ? ` · ${S.on[g].length}` : ""),
        shut ? null : el("div", { class: "sb-chips" }, chips.map(([v, n]) => { const on = S.on[g].includes(v); return el("button", { type: "button", class: on ? "on" : "", "aria-pressed": String(on), onclick: () => { S.on[g] = on ? S.on[g].filter((x) => x !== v) : [...S.on[g], v]; paint(); box.list.scrollTop = 0; } }, g === "use" ? word("kind", v) : g === "tags" ? word("tag", v) : v, " ", el("small", {}, String(n))); })));
    }).filter(Boolean));
    if (!box.filters.childElementCount) box.filters.hidden = true;
  }
  function paint() {
    if (!box.list) return;
    if (D.sounds.length && !D.sounds.some((i) => inPlace(i, S.place)) && !["fav", "mine"].includes(S.place)) S.place = D.sounds.some((i) => i.cat === "synth") ? "synth" : "all";
    paintPlaces(); box.find.placeholder = T("find"); box.find.setAttribute("aria-label", T("find")); if (box.close) box.close.title = T("close");
    const here = D.sounds.filter((i) => inPlace(i, S.place) && found(i)); paintFilters(here);
    const by = (i) => (S.sort === "owner" ? i.owner + " " : "") + nameOf(i), order = new Intl.Collator(lang === "zh" ? "zh" : "en", { numeric: true });
    view = here.filter((i) => GROUPS.every((g) => fits(i, g))).map((i) => [by(i), i]).sort((a, b) => order.compare(a[0], b[0]) * (S.down ? -1 : 1)).map((x) => x[1]);
    const col = (k) => el("button", { type: "button", class: S.sort === k ? "on" : "", onclick: () => { S.down = S.sort === k && !S.down; S.sort = k; keep(); paint(); } }, T(k), S.sort === k ? (S.down ? " ▾" : " ▴") : "");
    const any = q || GROUPS.some((g) => S.on[g].length);
    box.head.replaceChildren(...[col("name"), col("owner"), any ? el("button", { type: "button", onclick: () => { q = box.find.value = ""; S.on = { use: [], tags: [], owner: [] }; paint(); } }, "✕ " + T("clear")) : null, el("span", {}, T("count", view.length))].filter(Boolean));
    const top = box.list.scrollTop;
    box.list.replaceChildren(...view.map((i) => {
      const star = D.favourites.includes(i.spec);
      const row = el("div", { class: "sb-row" }, el("button", { type: "button", title: i.description || i.spec, onclick: () => O.open(i.spec, i) }, icon(i.cat), el("b", {}, nameOf(i)), el("small", {}, i.beside ? T("beside") : i.owner)),
        el("button", { type: "button", class: "sb-star" + (star ? " on" : ""), "aria-pressed": String(star), "aria-label": `${T("star")}: ${nameOf(i)}`, title: T("star"), onclick: async () => { try { D.favourites = (await api("/api/favourite", { spec: i.spec, on: !star })).favourites; paint(); } catch (e) { say(e.message, "err"); } } }, star ? "★" : "☆"));
      row.dataset.spec = i.spec; return row;
    }), ...(view.length ? [] : [el("div", { class: "sb-empty" }, T(S.place === "fav" && !any ? "noFav" : "none"))]), ...(O.extra ? [O.extra()].filter(Boolean) : []));
    box.list.scrollTop = top; mark(false);
  }
  // 现在开着的是哪一件：清单里亮着，底下写它是什么
  function mark(show = true) {
    if (!box.list) return;
    const now = O.current(); let at = null; for (const r of box.list.querySelectorAll(".sb-row")) { const on = r.dataset.spec === now; r.classList.toggle("on", on); r.firstChild.setAttribute("aria-current", String(on)); if (on) at = r; }
    if (at && show) at.scrollIntoView({ block: "nearest" });
    const i = D.sounds.find((x) => x.spec === now); box.about.hidden = !i;
    if (i) box.about.replaceChildren(...[el("b", {}, nameOf(i)), O.brief ? null : el("p", {}, i.description), el("div", { class: "sb-chips" }, [i.kind && word("kind", i.kind), ...i.tags.map((x) => word("tag", x))].filter(Boolean).map((x) => el("span", {}, x)))].filter(Boolean));
  }
  async function load() {
    const d = await api("/api/sounds"); if (O.only) d.sounds = d.sounds.filter((i) => O.only.test(i.spec));
    D = d; paint();
  }
  // o：open(写法, 那一件)、current() 现在开着的、only 只要哪些、actions 搜索底下放的按钮、extra() 清单末尾加的、close() 收起、brief 底下不写说明（页面别处有）、follow 上下键走到就打开
  function mount(at, o) {
    O = o; box = { places: el("nav", { class: "sb-places" }), find: el("input", { type: "text", id: "find", autocomplete: "off" }), filter: el("button", { type: "button", onclick: () => { S.filters = !S.filters; keep(); paint(); } }, icon("filter")), filters: el("div", { class: "sb-filters" }), head: el("div", { class: "sb-head" }), list: el("div", { class: "sb-list", id: "list" }), about: el("div", { class: "sb-about", hidden: true }), close: o.close && el("button", { type: "button", onclick: o.close }, icon("close")) };
    at.classList.add("sb");
    at.replaceChildren(box.places, el("div", { class: "sb-main" }, el("div", { class: "sb-top" }, el("label", {}, icon("find"), box.find), box.filter, box.close || null), o.actions || null, box.filters, box.head, box.list, box.about));
    let wait = null; box.find.oninput = () => { clearTimeout(wait); wait = setTimeout(() => { q = box.find.value.trim().toLowerCase(); paint(); box.list.scrollTop = 0; }, 120); };
    // 上下键：从搜索框走进清单，在清单里走
    at.addEventListener("keydown", (e) => {
      if (!["ArrowDown", "ArrowUp"].includes(e.key) || !(e.target === box.find || box.list.contains(e.target))) return;
      e.preventDefault(); e.stopPropagation();
      const rows = [...box.list.querySelectorAll(".sb-row")], n = rows.findIndex((r) => r.contains(e.target)), to = n < 0 ? (e.key === "ArrowDown" ? 0 : -1) : n + (e.key === "ArrowDown" ? 1 : -1);
      if (to < 0) { box.find.focus(); return; } if (!rows[to]) return;
      rows[to].firstChild.focus(); if (O.follow) { clearTimeout(wait); wait = setTimeout(() => O.open(rows[to].dataset.spec, view[to]), 150); }
    });
  }
  // 页面顶上的开关：图标、说明、开着没有
  function toggle(b, open) { b.classList.add("sb-toggle"); b.classList.toggle("on", open); b.replaceChildren(icon("panel")); b.title = T("toggle"); b.setAttribute("aria-label", T("toggle")); b.setAttribute("aria-expanded", String(open)); b.setAttribute("aria-controls", "browser"); return b; }
  return { mount, toggle, load, paint, mark, nameOf, word: (c) => word("cat", c), focus: () => box.find.focus(), go: (p) => { S.place = p; paint(); }, sounds: () => D.sounds, first: () => view[0],
    // 清单里的前一件、后一件；开着的不在清单里就从头来
    next: (d) => { const n = view.findIndex((i) => i.spec === O.current()); return n < 0 ? view[0] : view[(n + d + view.length) % view.length]; } };
})();
