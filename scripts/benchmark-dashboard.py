"""Local-only UI benchmark. Run with uv run --with playwright python scripts/benchmark-dashboard.py.
Requires the Vite dev server on 127.0.0.1:5179; all non-local requests are blocked.
"""
import json
from playwright.sync_api import sync_playwright

with sync_playwright() as p:
    print('Launching isolated headless browser',flush=True)
    browser=p.chromium.launch(executable_path=r'C:\Program Files\Google\Chrome\Application\chrome.exe',headless=True,timeout=15000,args=['--disable-gpu'])
    page=browser.new_page(viewport={'width':1600,'height':1000})
    cdp=page.context.new_cdp_session(page)
    cdp.send('Performance.enable')
    page.route('**/*',lambda route:route.continue_() if route.request.url.startswith('http://127.0.0.1:5179/') else route.abort())
    page.add_init_script("const NativeWebSocket=window.WebSocket; window.WebSocket=class extends NativeWebSocket {constructor(url,...args){super(['127.0.0.1','localhost'].includes(new URL(url,location.href).hostname)?url:'ws://127.0.0.1:9',...args)}}")
    errors=[]
    page.on('pageerror',lambda error:errors.append(str(error)))
    results=[]
    for count in [120,500]:
        print(f'Loading page for {count} points',flush=True)
        page.goto('http://127.0.0.1:5179/',wait_until='domcontentloaded',timeout=20000)
        page.get_by_role('button',name='随机生成',exact=True).wait_for()
        print('Dashboard ready; simulating download',flush=True)
        before={v['name']:v['value'] for v in cdp.send('Performance.getMetrics')['metrics']}
        result=page.evaluate('''async (count)=>{
            const state=document.querySelector('#app').__vue_app__._instance.setupState;
            let markerAdds=0;
            const observer=new MutationObserver(records=>{for(const record of records)for(const node of record.addedNodes)if(node.nodeType===1 && node.tagName.toLowerCase()==='path' && node.classList.contains('leaflet-interactive'))markerAdds++;});
            observer.observe(document.querySelector('#leaf_map'),{childList:true,subtree:true});
            const started=performance.now();
            state.isFetchRequested=true;
            state.handleWaypointMessage({type:'waypoint_download_start',total:count});
            const points=[];
            for(let i=0;i<count;i++){
                const wp={seq:i,lat:30.5217+i*0.00001,lon:114.3948+i*0.00001,alt:50,action:'none',hold_time_s:0,speed_m_s:null};
                points.push(wp);state.handleWaypointMessage({type:'waypoint',total_count:count,data:wp});
                await new Promise(resolve=>setTimeout(resolve,5));
            }
            state.handleWaypointMessage({type:'waypoints_complete',count,waypoints:points});
            await new Promise(resolve=>setTimeout(resolve,500));
            observer.disconnect();
            return {points:count,elapsed_ms:Math.round(performance.now()-started),svg_path_creations:markerAdds,rendered_paths:document.querySelectorAll('#leaf_map path.leaflet-interactive').length,received:state.waypointStats.received};
        }''',count)
        assert result['received']==count,result
        assert result['rendered_paths']==count+1,result
        assert result['svg_path_creations']<=count+2,result
        after={v['name']:v['value'] for v in cdp.send('Performance.getMetrics')['metrics']}
        result['main_thread_task_ms']=round((after.get('TaskDuration',0)-before.get('TaskDuration',0))*1000)
        cdp.send('HeapProfiler.collectGarbage')
        heap={v['name']:v['value'] for v in cdp.send('Performance.getMetrics')['metrics']}
        result['js_heap_mb_after_gc']=round(heap.get('JSHeapUsedSize',0)/1024/1024,2)
        results.append(result)
        print(json.dumps(result),flush=True)
    browser.close()
    assert not errors,errors
    print(json.dumps({'results':results,'page_errors':errors},indent=2))
