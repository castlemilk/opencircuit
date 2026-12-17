(() => {
  const group = document.querySelector("[data-views]");
  if (!group) return;
  const list = group.querySelector(".tabs");
  const tabs = Array.from(list.querySelectorAll("a"));
  const panels = tabs.map(tab => document.querySelector(tab.hash));
  if (panels.some(panel => !panel)) return;
  list.setAttribute("role", "tablist");
  tabs.forEach((tab, i) => {
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", panels[i].id);
    panels[i].setAttribute("role", "tabpanel");
    panels[i].setAttribute("aria-labelledby", tab.id);
    tab.addEventListener("click", event => {
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      event.preventDefault();
      select(i);
      history.replaceState(null, "", tab.hash);
    });
    tab.addEventListener("keydown", event => {
      const next = ({ArrowRight: (i+1)%tabs.length, ArrowLeft: (i+tabs.length-1)%tabs.length, Home: 0, End: tabs.length-1, " ": i})[event.key];
      if (!Number.isInteger(next)) return;
      event.preventDefault();
      select(next);
      tabs[next].focus();
      history.replaceState(null, "", tabs[next].hash);
    });
  });
  function select(active) {
    tabs.forEach((tab, i) => {
      tab.setAttribute("aria-selected", String(active === i));
      tab.tabIndex = active === i ? 0 : -1;
      panels[i].hidden = active !== i;
    });
  }
  function fromHash() {
    const i = tabs.findIndex(t => t.hash === location.hash || "#"+t.id === location.hash);
    select(Math.max(0, i));
  }
  fromHash();
  addEventListener("hashchange", fromHash);
})();
