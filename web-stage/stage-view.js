export function mountStage(d,a){const t=document.createElement("template");t.innerHTML=`
    <div data-stage="world" aria-hidden="true">
      <div data-stage="camera">
        <div class="ktory-picture" data-stage="bg"></div>
        <div class="ktory-portrait" data-stage="left"></div>
        <div class="ktory-portrait" data-stage="center"></div>
        <div class="ktory-portrait" data-stage="right"></div>
        <div class="ktory-picture" data-stage="cg"></div>
        <div class="ktory-overlay" data-stage="tint"></div>
      </div>
    </div>
    <div class="ktory-overlay" data-stage="cg-curtain" aria-hidden="true"></div>
    <div class="ktory-overlay" data-stage="bg-curtain" aria-hidden="true"></div>
    <div class="ktory-overlay" data-stage="mask" aria-hidden="true"></div>
    <div class="ktory-overlay" data-stage="cover" aria-hidden="true"></div>
    <div class="ktory-overlay" data-stage="flash" aria-hidden="true"></div>
  `,d.classList.add("ktory-stage"),a.dataset.stage="dialogue",a.before(t.content)}
