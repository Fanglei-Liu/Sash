"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const withCheckout = require("./disposable.cjs");
const start = require("./session.cjs");

const form = {old:"OLD", new:"NEW", scope:"working", paths:[]};
function fixture(body) {
  return withCheckout(({cwd, env, run, sash, writer, python}) => {
    const program = JSON.parse(run(python, ["-I","-S","-B","-c",
      "import json, sys; print(json.dumps(sys.executable))"]));
    const canonical = fs.realpathSync.native;
    const host = {cwd:canonical(cwd),env,sash:canonical(sash),editor:canonical(writer),python:canonical(program)};
    const read = name => fs.readFileSync(path.join(cwd,name));
    const write = (name, data) => fs.writeFileSync(path.join(cwd,name),data);
    return body({host,read,write,run});
  });
}

test("expand the reviewed selection once with the original launch settings", () =>
  fixture(async ({host,read,write,run}) => {
    const {cwd,env,python,sash,editor} = host;
    const a = "a [one] & O'Brien.ini", b = "b 船.ini";
    write(a,"staged edit");
    run("git",["-c","core.autocrlf=false","--literal-pathspecs","add","--",a]);
    const index = read(".git/index");
    write(a,"# OLD OLD\r\nvalue=OLD");
    write(b,Buffer.from("\uFEFFOLD","utf16le"));
    const input = {...form,paths:[a,b]};
    let calls = 0, choice, release;
    const gate = new Promise(resolve => {release=resolve;});
    host.approve = async text => {
      calls++;
      const request = JSON.parse(text);
      assert.deepEqual(request, {
        cwd,program:python,argv:["-I","-S","-B",editor,"--sash",sash,
          choice.id,"--old","OLD","--new","NEW","--scope","working","--expect","2",
          "--keep-line",a+":1","--receipt","--write",a,b],
        search:formWithPaths, requireOnlyKept:true,
      });
      return gate;
    };
    const formWithPaths = {...input,paths:[a,b]};
    const pending = start(host,input);
    input.paths.length = 0;
    host.cwd = "other";
    host.python = host.editor = host.sash = "wrong";
    host.approve = () => false;
    env.SASH_STATE_DIR = path.join(cwd,"changed");
    const session = await pending;
    const {id,files} = JSON.parse(session.text);
    assert.deepEqual(files.map(f=>f.path),[a,b]);
    assert.deepEqual(session.preview({keepPrefix:"#"}).keep,[[1,1]]);
    choice = {id,expect:2,write:[1,2],keep:[[1,1]]};
    await assert.rejects(session.request({...choice,id:"stale"}), /selection/);
    await assert.rejects(session.request({...choice,write:[1]}), /every target/);
    await assert.rejects(session.request({...choice,approve:true}), /unexpected argument/);
    assert.equal(calls,0);
    const result = session.request(choice);
    choice.write.pop();
    choice.keep[0][1] = 2;
    await assert.rejects(session.request(choice), /already selected/);
    assert.equal(calls,1);
    assert.equal(read(a).toString(),"# OLD OLD\r\nvalue=OLD");
    release(true);
    const receipt = await result;
    assert.equal(receipt.id,id);
    assert.deepEqual(receipt.changed,[a,b]);
    assert.deepEqual(receipt.remaining,[{path:a,line:1,column:3},{path:a,line:1,column:7}]);
    assert.equal(receipt.indexSame,true);
    assert.equal(read(a).toString(),"# OLD OLD\r\nvalue=NEW");
    assert.equal(read(b).toString("utf16le"),"\uFEFFNEW");
    assert.deepEqual(read(".git/index"),index);
    assert.equal(fs.existsSync(env.SASH_STATE_DIR),false);
    console.log("PASS one approval, fixed state, literal paths and original staged bytes");
  }));

test("a refused, interrupted or failed approval consumes the request without editing", () =>
  fixture(async ({host,read,write}) => {
    write("a","OLD");
    for (const decision of [false,"true",undefined,"error","cancel"]) {
      const controller = new AbortController();
      let calls = 0;
      const session = await start({...host,signal:controller.signal,approve:async () => {
        calls++;
        if (decision==="cancel") controller.abort();
        if (decision==="error") throw Error("closed dialog");
        return decision==="cancel" || decision;
      }},form);
      const choice = {id:JSON.parse(session.text).id,expect:1,write:[1]};
      await assert.rejects(session.request(choice), /approved|interrupted|closed dialog/);
      await assert.rejects(session.request(choice), /already selected/);
      assert.equal(calls,1);
      assert.equal(read("a").toString(),"OLD");
    }
    console.log("PASS denied and cancelled approvals leave the checkout alone");
  }));

test("bind trusted launch paths before reading and keep the editor out of the project", () =>
  fixture(async ({host,write}) => {
    write("a","OLD");
    await assert.rejects(start(host,form), /approval/);
    host.approve = () => assert.fail("unexpected approval");
    const alias = path.join(path.dirname(host.cwd),"alias");
    fs.symlinkSync(host.cwd,alias,process.platform==="win32"?"junction":"dir");
    for (const field of ["python","editor"]) {
      const name = path.basename(host[field]);
      write(name,"untrusted");
      await assert.rejects(start({...host,[field]:name},form), /absolute/);
      await assert.rejects(start({...host,[field]:path.join(alias,name)},form), /outside/);
    }
    await assert.rejects(start(host,{...form,new:"NEW_OLD"}), /contains OLD/);
    for (const matchPolicy of [null,false,"ignore"]) {
      await assert.rejects(start({...host,matchPolicy},form),/invalid matchPolicy/);
    }
    await assert.rejects(start(host,{...form,matchPolicy:"replaceOnce"}),/unexpected argument/);
    await assert.rejects(start(host,{...form,approve:true}), /unexpected argument/);
    await assert.rejects(start(host,{...form,nativeEditor:host.sash}), /unexpected argument/);
    if (process.platform !== "win32") {
      const {cwd,env,sash,approve} = host;
      await assert.rejects(start({cwd,env,sash,approve,nativeEditor:sash},form), /requires Windows/);
    }
    assert.equal(fs.existsSync(host.env.SASH_STATE_DIR),false);
  }));

test("retain stale plan evidence and refuse predictable boundary hits before approval", () =>
  fixture(async ({host,read,write}) => {
    write("a","x=OLD");
    const drift = await start({...host,approve:text=>{
      assert.deepEqual(JSON.parse(text).argv.slice(-2),["--write","a"]);
      write("a","y=OLD");
      return true;
    }},form);
    const choice = session => ({id:JSON.parse(session.text).id,expect:1,write:[1]});
    await assert.rejects(drift.request(choice(drift)),e=>{
      assert.equal(e.report.phase,"plan");
      assert.deepEqual(e.report.written,[]);
      assert.equal(e.report.sash.reason,"changed_since_search");
      return true;
    });
    assert.equal(read("a").toString(),"y=OLD");
    await assert.rejects(drift.request(choice(drift)),/already selected/);

    // Removing the final c from the matched abc forms another abc with the next byte.
    write("a","abcc");
    const edge = await start({...host,approve:()=>assert.fail("unexpected approval")},
      {...form,old:"abc",new:"ab"});
    await assert.rejects(edge.request(choice(edge)),/creates OLD/);
    await assert.rejects(edge.request(choice(edge)),/already selected/);
    assert.equal(read("a").toString(),"abcc");
    console.log("PASS drift and boundary-created OLD cannot trigger a retry");
  }));

const {propose} = require("./session.cjs");

test("show every original hit and the exact invocation together before a separate choice", () =>
  fixture(async ({host,read,write}) => {
    const a = "a '船'.ini", b = "b.ini", c = "c.ini";
    const line = "# OLD OLD\u202e";
    write(a,line);
    write(b,"# OLD\r\nOLD");
    write(c,"OLD");
    const input = {...form,paths:[a,b,c]}, rule = {keepPrefix:"#"};
    let calls = 0, id;
    host.chooseAndApprove = async text => {
      calls++;
      assert.ok(!text.includes("\u202e"));
      const request = JSON.parse(text);
      id = request.review.id;
      assert.deepEqual(request.rule,{keepPrefix:"#"});
      assert.deepEqual(request.review.files,[
        {file:1,path:a,encoding:"utf-8",hits:[[1,3,line],[1,7,line]]},
        {file:2,path:b,encoding:"utf-8",hits:[[1,3,"# OLD"],[2,1,"OLD"]]},
        {file:3,path:c,encoding:"utf-8",hits:[[1,1,"OLD"]]},
      ]);
      assert.deepEqual(request.invocation,{
        cwd:host.cwd,program:host.python,search:{...form,paths:[a,b,c]},requireOnlyKept:true,
        argv:["-I","-S","-B",host.editor,"--sash",host.sash,id,"--old","OLD","--new","NEW",
          "--scope","working","--expect","2","--keep-line",a+":1","--keep-line",b+":1",
          "--receipt","--write",b,c],
      });
      assert.equal(read(b).toString(),"# OLD\r\nOLD");
      return {id,expect:2,write:[2,3],keep:[[1,1],[2,1]]};
    };
    const pending = propose(host,input,rule);
    input.paths.length = 0;
    rule.keepPrefix = "!";
    host.chooseAndApprove = () => assert.fail("changed callback");
    const result = await pending;
    assert.equal(calls,1);
    assert.equal(result.id,id);
    assert.deepEqual(result.changed,[b,c]);
    assert.deepEqual(result.remaining,[
      {path:a,line:1,column:3},{path:a,line:1,column:7},{path:b,line:1,column:3},
    ]);
    assert.equal(read(a).toString(),line);
    assert.equal(read(b).toString(),"# OLD\r\nNEW");
    assert.equal(read(c).toString(),"NEW");
    console.log("PASS one review binds original rows, protected lines and exact approved invocation");
  }));

test("refuse unavailable rules and mismatched choices even when edit totals agree", () =>
  fixture(async ({host,read,write}) => {
    write("a","# OLD\nOLD");
    write("b","OLD");
    let calls = 0;
    host.approve = host.chooseAndApprove = () => { calls++; return true; };
    for (const rule of [undefined,{}, {all:false},{all:true,keepPrefix:"#"}, {keepPrefix:"!"}]) {
      await assert.rejects(propose(host,form,rule));
    }
    await assert.rejects(propose({...host,chooseAndApprove:undefined},form,{all:true}));
    assert.equal(calls,0);
    const rule = {keepPrefix:"#"};
    for (const decide of [
      () => false, () => true, () => {throw Error("closed");},
      x => ({...x,id:"stale"}), x => ({...x,expect:1}), x => ({...x,write:[1]}),
      x => ({...x,write:[2,1]}), x => ({...x,keep:[[1,2]]}),
      x => ({...x,approve:true}), x => ({...x,matchPolicy:"replaceOnce"}),
      (x,controller) => {controller.abort(); return x;},
    ]) {
      const controller = new AbortController();
      const before = calls;
      const chooseAndApprove = text => {
        const {review:{id}} = JSON.parse(text);
        calls++;
        return decide({id,expect:2,write:[1,2],keep:[[1,1]]},controller);
      };
      await assert.rejects(propose({...host,chooseAndApprove,signal:controller.signal},form,rule));
      assert.equal(calls,before+1);
      assert.equal(read("a").toString(),"# OLD\nOLD");
      assert.equal(read("b").toString(),"OLD");
    }
    write("a","# OLD\n# OLD");
    const before = calls;
    await assert.rejects(propose(host,{...form,paths:["a"]},rule));
    assert.equal(calls,before);
  }));

test("all requires explicit empty exceptions and refuses predictable new hits", () =>
  fixture(async ({host,read,write}) => {
    write("a","OLD");
    const choice = text => ({id:JSON.parse(text).review.id,expect:1,write:[1]});
    await assert.rejects(propose({...host,chooseAndApprove:choice},form,{all:true}));
    assert.equal(read("a").toString(),"OLD");
    await assert.rejects(propose({...host,chooseAndApprove:text => {
      write("a","changed OLD");
      return {...choice(text),keep:[]};
    }},form,{all:true}),e => {
      assert.equal(e.report.phase,"plan");
      assert.deepEqual(e.report.written,[]);
      return true;
    });
    assert.equal(read("a").toString(),"changed OLD");
    host.chooseAndApprove = text => ({...choice(text),keep:[]});
    const result = await propose(host,form,{all:true});
    assert.deepEqual(result.remaining,[]);
    assert.equal(read("a").toString(),"changed NEW");
    write("a","abcc");
    host.chooseAndApprove = () => assert.fail("unexpected approval");
    const input = {...form,old:"abc",new:"ab"};
    await assert.rejects(propose(host,input,{all:true,matchPolicy:"replaceOnce"}),/unexpected argument/);
    await assert.rejects(propose(host,input,{all:true}),/creates OLD/);
    assert.equal(read("a").toString(),"abcc");
    host.matchPolicy = "replaceOnce";
    host.chooseAndApprove = text => {
      const packet = JSON.parse(text);
      assert.deepEqual(packet.invocation.expectedRemaining,[{path:"a",line:1,column:1}]);
      return {...choice(text),keep:[]};
    };
    const once = await propose(host,input,{all:true});
    assert.deepEqual(once.remaining,[{path:"a",line:1,column:1}]);
    assert.equal(read("a").toString(),"abc");
  }));

test("the host selects a literal single pass with an exact remaining set", () =>
  fixture(async ({host,read,write}) => {
    write("a","# OLD\r\n🚢OLDOLD");
    write("b","# OLD OLD");
    const expected = [
      {path:"a",line:1,column:3},{path:"a",line:2,column:4},{path:"a",line:2,column:9},
      {path:"b",line:1,column:3},{path:"b",line:1,column:7},
    ];
    host.matchPolicy = "replaceOnce";
    host.approve = text => {
      const packet = JSON.parse(text);
      assert.equal(packet.requireOnlyKept,false);
      assert.equal(packet.matchPolicy,"replaceOnce");
      assert.deepEqual(packet.expectedRemaining,expected);
      assert.equal(read("a").toString(),"# OLD\r\n🚢OLDOLD");
      return true;
    };
    const opening = start(host,{...form,new:"$&OLD"});
    host.matchPolicy = "onlyKept";
    const session = await opening;
    const choice = {id:JSON.parse(session.text).id,expect:2,write:[1],keep:[[1,1],[2,1]]};
    await assert.rejects(session.request({...choice,expectedRemaining:[]}),/unexpected argument/);
    const receipt = await session.request(choice);
    assert.deepEqual(receipt.remaining,expected);
    assert.equal(read("a").toString(),"# OLD\r\n🚢$&OLD$&OLD");
    assert.equal(read("b").toString(),"# OLD OLD");
    await assert.rejects(session.request(choice),/already selected/);
    console.log("PASS one literal pass binds predicted and protected positions");
  }));

test("do not offer a proposal beyond the receipt limit", () =>
  fixture(async ({host,read,write}) => {
    const source = "OLD\n".repeat(683);
    write("a",source);
    host.matchPolicy = "replaceOnce";
    host.chooseAndApprove = () => assert.fail("unexpected approval");
    await assert.rejects(propose(host,{...form,new:"OLDOLDOLD"},{all:true}),/2048/);
    assert.equal(read("a").toString(),source);
  }));
