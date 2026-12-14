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
    await assert.rejects(start(host,{...form,approve:true}), /unexpected argument/);
    assert.equal(fs.existsSync(host.env.SASH_STATE_DIR),false);
  }));

test("retain evidence of a stale plan and of new OLD positions after writing", () =>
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
    const edge = await start({...host,approve:text=>{
      assert.deepEqual(JSON.parse(text).argv.slice(-2),["--write","a"]);
      return true;
    }},{...form,old:"abc",new:"ab"});
    await assert.rejects(edge.request(choice(edge)),e=>{
      assert.match(e.message,/positions differ/);
      assert.deepEqual(e.report.written,["a"]);
      assert.equal(e.report.verdict,"passed");
      assert.deepEqual(e.report.verification.receipt.remaining,[{path:"a",positions:[[1,1]]}]);
      return true;
    });
    await assert.rejects(edge.request(choice(edge)),/already selected/);
    assert.equal(read("a").toString(),"abc");
    console.log("PASS drift before writing and boundary matches after writing cannot trigger a retry");
  }));
