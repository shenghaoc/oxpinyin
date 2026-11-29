use super::*;
use crate::test_support::{TempUserDir, candidate, finalize_public_context, open_at};
use oxpinyin::__internal::facade::ContextCoreStorage as _;
use oxpinyin::input::OptionBits;

#[test]
fn handles_retain_context_and_borrow_the_live_backing() {
    let user = TempUserDir::new("state-handles");
    let (context, instance) = open_at(&user.path);

    // SAFETY: the fixture created both handles. Each borrow ends before the
    // next mutable access. The candidate stays in the current snapshot.
    let weak = unsafe {
        context_mut(context).core.set_options(OptionBits::USE_TONE);
        let row = candidate(instance, "nihao", 0);
        let view = instance_ref(instance);
        let first = view.state.candidates.iter().next().unwrap();
        assert_eq!(candidate_ptr(first), row);
        assert!(std::ptr::eq(candidate_ref(row), first));
        assert!(crate::sentence::pinyin_guess_sentence(instance));
        let weak = Rc::downgrade(&context_owner(context));
        finalize_public_context(context, instance);
        weak
    };

    // SAFETY: the instance retains the context allocation after fini. All
    // calls are serial and the last borrow ends before the instance is freed.
    unsafe {
        assert!(
            weak.upgrade()
                .is_some_and(|owner| Rc::ptr_eq(&owner, instance_ref(instance).owner))
        );
        // A write through the mutable view of the instance state is what the
        // next shared view reads.
        assert!(
            instance_ref(instance)
                .state
                .candidates
                .iter()
                .next()
                .is_some()
        );
        instance_mut(instance).state.candidates.clear();
        assert!(
            instance_ref(instance)
                .state
                .candidates
                .iter()
                .next()
                .is_none()
        );
        let owner = Rc::clone(instance_ref(instance).owner);
        assert!(!owner_ref(&owner).core.user_store().is_modified());
        assert!(crate::candidates::pinyin_train(instance, 0));
        assert!(owner_ref(&owner).core.user_store().is_modified());
        drop(owner);
        crate::instance::pinyin_free_instance(instance);
    }
    assert!(weak.upgrade().is_none());
}
