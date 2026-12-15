import { join } from "node:path";

import type { BrowserCommand } from "../BrowserCommand.ts";

/** Verify submission geometry through actual composer keyboard input. */
export async function verifyConversationSubmit(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation-submit'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    await browser("set", "viewport", "1280", "900");
    await browser("set", "media", "light", "no-preference");
    await browser("hover", ".context-details-trigger");
    await browser("wait", ".conversation-details .copy-button");
    await browser(
        "eval",
        `(async () => {
        Object.defineProperty(navigator,'clipboard',{configurable:true,value:{write:async items=>{window.copiedDetail=await (await items[0].getType('text/plain')).text();}}});
        const entries=[...document.querySelectorAll('.conversation-context > div')];
        const copyable=entries.filter(entry=>entry.querySelector('.copy-button'));
        if(copyable.length!==2) throw Error('Expected directory and conversation ID copy controls');
        for(const entry of copyable) {
            const value=entry.querySelector('dd').textContent.trim();
            const button=entry.querySelector('.copy-button');
            button.click();
            await new Promise(resolve=>setTimeout(resolve,80));
            if(window.copiedDetail!==value || !button.classList.contains('copied')) throw Error('Metadata copy lost its exact value or feedback');
        }
        await new Promise(resolve=>setTimeout(resolve,1600));
        if(document.querySelector('.conversation-context .copied')) throw Error('Metadata copy confirmation did not reset');
        return true;
    })()`
    );
    await browser("hover", "header h1");
    await browser("press", "Escape");

    await browser(
        "eval",
        `window.publishContinuousTranscript(Array.from({length:40}, (_,index)=>({
        id:'submit-history-'+index,role:index%2?'assistant':'user',
        text:index%2?'A stable answer.\\n\\n'+ 'Existing conversation content. '.repeat(30):'Question '+index
    }))); true`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('article[data-message-id=submit-history-39] .markdown-body')"
    );
    await browser("wait", "500");
    await browser("fill", "[data-composer]", "Test submission layout");
    await browser(
        "eval",
        `(() => {
        window.submitFrames=[];
        const sample=()=>{
            const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
            const article=document.querySelector('article[data-message-id=submit-history-39]');
            window.submitFrames.push({time:performance.now(),top:viewport.scrollTop,height:viewport.scrollHeight,
                answer:article?.getBoundingClientRect().top,composer:document.querySelector('.composer-row').getBoundingClientRect().top,
                working:!!document.querySelector('.working-indicator'),
                activityHeight:document.querySelector('.working-indicator')?.closest('.virtual-row')?.getBoundingClientRect().height,
                latestArrow:!!document.querySelector('.latest-message')});
            if(window.submitFrames.length<100) requestAnimationFrame(sample);
        };
        requestAnimationFrame(sample); return true;
    })()`
    );
    await browser("press", "Enter");
    await browser("wait", "--fn", "window.submitFrames.length===100");
    await browser(
        "eval",
        `(() => {
        const frames=window.submitFrames;
        if(frames.some(frame=>frame.latestArrow)) throw Error('Submission flashed latest-message arrow while following');
        for(let index=1;index<frames.length;index++) {
            if(frames[index].answer > frames[index-1].answer + 1) throw Error('Submission reversed visible content: '+JSON.stringify(frames));
            if(Math.abs(frames[index].composer-frames[0].composer)>.5) throw Error('Single-line submission shifted composer');
        }
        const heights=new Set(frames.filter(frame=>frame.working).map(frame=>Math.round(frame.activityHeight*10)));
        if(heights.size<4) throw Error('Working row appeared without height motion');
        return JSON.stringify({submissionFrames:frames});
    })()`
    );
    await browser(
        "eval",
        `(async () => {
        window.publishSubmissionReply(false);
        const samples=[];
        let arrowFlashed=false;
        for(let frame=0; frame<35; frame++) {
            await new Promise(requestAnimationFrame);
            if(document.querySelector('.latest-message')) arrowFlashed=true;
            const row=document.querySelector('article[data-message-id=submission-answer]')?.closest('.virtual-row');
            if(row) samples.push(Number(getComputedStyle(row).opacity));
        }
        if(arrowFlashed) throw Error('First reply flashed latest-message arrow while following');
        if(!samples.some(value=>value>0 && value<1) || samples.at(-1)!==1) {
            throw Error('Live assistant insertion lost motion: '+JSON.stringify(samples));
        }
        return {answerOpacity:samples};
    })()`
    );
    await browser("wait", "article[data-message-id=submission-answer] .markdown-body");
    await browser("wait", "400");
    await browser(
        "eval",
        `(async () => {
        const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
        viewport.dispatchEvent(new WheelEvent('wheel',{deltaY:-40,bubbles:true}));
        viewport.scrollTop-=40;
        await new Promise(requestAnimationFrame);
        const row=document.querySelector('.working-indicator').closest('.virtual-row');
        const frames=[];
        window.publishSubmissionReply(true);
        for(let frame=0;frame<40;frame++) {
            await new Promise(resolve=>requestAnimationFrame(()=>setTimeout(resolve,0)));
            frames.push({height:row.isConnected?row.getBoundingClientRect().height:0,answer:document.querySelector('article[data-message-id=submission-answer]').getBoundingClientRect().top});
        }
        if(new Set(frames.map(frame=>Math.round(frame.height*10))).size<4) throw Error('Working row disappeared without layout motion: '+JSON.stringify(frames));
        if(frames.at(-1).height!==0) throw Error('Working row remained after completion');
        return JSON.stringify({completionFrames:frames});
    })()`
    );
    await browser("fill", "[data-composer]", "Second submission");
    await browser("press", "Enter");
    await browser("wait", ".working-indicator");
    await browser("set", "media", "light", "reduced-motion");
    await browser(
        "eval",
        `(async () => {
        await new Promise(requestAnimationFrame);
        for(const row of document.querySelectorAll('.virtual-row')) {
            if(row.getAnimations().some(animation=>animation.playState==='running')) throw Error('Row motion continues after reduced motion changed');
        }
        if(document.querySelector('.working-mark').getAnimations().length) throw Error('Breathing ignores reduced motion');
        return true;
    })()`
    );
    await browser("eval", "window.publishSubmissionReply(true); true");
    await browser("wait", "--fn", "!document.querySelector('.working-indicator')");
    await browser("set", "media", "light", "no-preference");
    await browser(
        "eval",
        `(async () => {
        const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
        const samples=[];
        for(let step=1;step<=6;step++) {
            window.publishSubmissionReply(false,40+step*50);
            await new Promise(resolve=>setTimeout(resolve,180));
            samples.push({top:viewport.scrollTop,gap:viewport.scrollHeight-viewport.clientHeight-viewport.scrollTop});
        }
        await new Promise(resolve=>setTimeout(resolve,600));
        if(viewport.scrollHeight-viewport.clientHeight-viewport.scrollTop>2) throw Error('Streaming did not follow: '+JSON.stringify(samples));
        viewport.dispatchEvent(new WheelEvent('wheel',{deltaY:-240,bubbles:true}));
        viewport.scrollTop-=240;
        await new Promise(resolve=>setTimeout(resolve,100));
        const paused=viewport.scrollTop;
        window.publishSubmissionReply(false,400);
        await new Promise(resolve=>setTimeout(resolve,400));
        if(Math.abs(viewport.scrollTop-paused)>1) throw Error('Streaming overrode user scroll');
        viewport.scrollTop=viewport.scrollHeight;
        await new Promise(resolve=>setTimeout(resolve,100));
        window.publishSubmissionReply(false,450);
        await new Promise(resolve=>setTimeout(resolve,600));
        if(viewport.scrollHeight-viewport.clientHeight-viewport.scrollTop>2) throw Error('Returning to bottom did not resume following');
        window.publishSubmissionReply(false,40);
        await new Promise(resolve=>setTimeout(resolve,500));
        if(samples.at(-1).top<=samples[0].top+100) throw Error("Fixture did not render growing output: "+JSON.stringify(samples));
        return samples;
    })()`
    );
    await browser(
        "eval",
        `window.publishContinuousTranscript([
        {id:'nested-user',role:'user',text:'Inspect activity while streaming'},
        ...Array.from({length:100},(_,i)=>({id:'nested-tool-'+i,role:'tool',text:'Activity '+i,details:{activity:true,timestamp:null,durationMs:null,attachments:[],summary:'Ran command '+i}}))
    ]); window.publishSubmissionReply(false); true`
    );
    await browser("wait", "button.activity-summary");
    await browser(
        "eval",
        `(async()=>{
        const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
        viewport.dispatchEvent(new WheelEvent('wheel',{deltaY:100,bubbles:true}));
        viewport.scrollTop=viewport.scrollHeight;
        await new Promise(resolve=>setTimeout(resolve,300));
        const samples=[];
        for(let i=1;i<=8;i++) {
            window.publishSubmissionReply(false,40+i*50);
            await new Promise(resolve=>setTimeout(resolve,200));
            samples.push({top:viewport.scrollTop,gap:viewport.scrollHeight-viewport.clientHeight-viewport.scrollTop});
        }
        await new Promise(resolve=>setTimeout(resolve,600));
        if(viewport.scrollHeight-viewport.clientHeight-viewport.scrollTop>2) throw Error('Expanded activity broke following: '+JSON.stringify(samples));
        if(samples.at(-1).top<=samples[0].top+100) throw Error("Fixture did not render growing output: "+JSON.stringify(samples));
        return samples;
    })()`
    );
    await browser(
        "eval",
        `(async () => {
        const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
        const frames=[viewport.scrollTop];
        window.publishSubmissionReply(false,520);
        for(let i=0;i<55;i++) {
            await new Promise(requestAnimationFrame);
            if(!document.querySelector('.conversation-scroll')) throw Error('Conversation crashed during streaming');
            frames.push(viewport.scrollTop);
        }
        const distance=frames.at(-1)-frames[0];
        const steps=frames.slice(1).map((position,index)=>position-frames[index]);
        if(distance<100 || new Set(frames).size<5 || Math.max(...steps)>distance*.7 || Math.min(...steps)<-1) throw Error('Streaming lacks continuous forward motion: '+JSON.stringify(frames));
        window.streamMotionFrames=frames;
        return {distance,maxStep:Math.max(...steps),frames};
    })()`
    );
    await browser("set", "media", "light", "reduced-motion");
    await browser("eval", `window.publishSubmissionReply(false,580); true`);
    await browser(
        "wait",
        "--fn",
        `(() => {const v=document.querySelector('.conversation-scroll .scroll-viewport');return v && v.scrollHeight-v.clientHeight-v.scrollTop<=2})()`
    );
    await browser("set", "media", "light", "no-preference");
    await browser("screenshot", join(output, "submitted.png"));
}
