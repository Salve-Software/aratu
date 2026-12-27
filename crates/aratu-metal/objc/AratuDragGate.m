#import "AratuDragGate.h"

#import <UIKit/UIGestureRecognizerSubclass.h>

#import "AratuHostedView.h"

// The pans of UIKit begin at 10 points, and this one has to come first.
static const CGFloat kDecisionDistance = 8;

@interface AratuDragGate () <UIGestureRecognizerDelegate>
@end

@implementation AratuDragGate {
    __weak UITouch *_finger;
    CGPoint _start;
}

- (instancetype)initWithTarget:(id)target action:(SEL)action {
    if ((self = [super initWithTarget:target action:action])) {
        self.cancelsTouchesInView = NO;
        self.delaysTouchesEnded = NO;
        self.delegate = self;
    }
    return self;
}

- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [super touchesBegan:touches withEvent:event];
    if (_finger == nil) {
        _finger = touches.anyObject;
        _start = [_finger locationInView:self.view];
    }
}

- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [super touchesMoved:touches withEvent:event];
    if (self.state != UIGestureRecognizerStatePossible) {
        self.state = UIGestureRecognizerStateChanged;
        return;
    }
    CGPoint now = [_finger locationInView:self.view];
    if (MAX(fabs(now.x - _start.x), fabs(now.y - _start.y)) >= kDecisionDistance) {
        UIView<AratuHostedView> *app = (UIView<AratuHostedView> *)self.view;
        BOOL isTaken = [app aratu_takesDragFrom:_start to:now];
        self.state = isTaken ? UIGestureRecognizerStateBegan : UIGestureRecognizerStateFailed;
    }
}

- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [super touchesEnded:touches withEvent:event];
    if (_finger == nil || [touches containsObject:_finger]) {
        BOOL isOpen = self.state == UIGestureRecognizerStatePossible;
        self.state = isOpen ? UIGestureRecognizerStateFailed : UIGestureRecognizerStateEnded;
    }
}

- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [super touchesCancelled:touches withEvent:event];
    BOOL isOpen = self.state == UIGestureRecognizerStatePossible;
    self.state = isOpen ? UIGestureRecognizerStateFailed : UIGestureRecognizerStateCancelled;
}

- (void)reset {
    [super reset];
    _finger = nil;
}

- (BOOL)isDragAroundView:(UIGestureRecognizer *)other {
    UIView *view = other.view;
    BOOL isDrag = [other isKindOfClass:UIPanGestureRecognizer.class] ||
                  [other isKindOfClass:UISwipeGestureRecognizer.class];
    return isDrag && view != nil && view != self.view && [self.view isDescendantOfView:view];
}

- (BOOL)gestureRecognizer:(UIGestureRecognizer *)gate
    shouldBeRequiredToFailByGestureRecognizer:(UIGestureRecognizer *)other {
    return [self isDragAroundView:other];
}

- (BOOL)gestureRecognizer:(UIGestureRecognizer *)gate
    shouldRecognizeSimultaneouslyWithGestureRecognizer:(UIGestureRecognizer *)other {
    return ![self isDragAroundView:other];
}

@end
